// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry statements on the placed rows (proposals/done/stick_blocks.md,
//! "Correspondences"): each statement's correspondence, the gaps that the
//! statements whose correspondences pair nodes keep each other's images
//! held equal, the refusal of pinned images that the rows place at other
//! widths, the refusal of unequal-height image rows whose derived equal gaps
//! contradict their statement's paired native pins, and the refusal of a
//! matched group whose centroids the gaps that the lowering derives could
//! move apart.
//!
//! A statement's pairs are the front end's (`Judged::images`); the
//! expansion takes each two points that are images to the nodes that it
//! made of them, as a picture's `_correspond` pairs its points:
//!
//! - two sets of contacts or gate straps that a wire, a rail or a strap
//!   takes, a row of cells' pins among them, by where the rows place their
//!   contacts: a contact's image is the image set's contact at its mirror
//!   place on its layer, its window (placed.proto's `Contact.shape`) the
//!   same across x under `mirror_y`, and mirrored about the statement's
//!   centre under `mirror_x` and `half_turn`, the frame's axis, the rows'
//!   `|`, or a written `about`'s; each contact's via, or its pin on a rail,
//!   pairs with its image's (stick_format.md, "Symmetry"). The layers count
//!   as the front end can't judge them: a cell's pins are on its child's
//!   layers, which it doesn't know, so two joins on a wire's layer whose
//!   pins stand at each other's mirror places on m2 and on m3, whose vias
//!   differ, are no images (proposals/done/stick_hierarchy.md, "Symmetry over
//!   cells"). A contact with no image there pairs with nothing, as the
//!   statement doesn't hold it. So a set that is its own image pairs its contacts
//!   that stand at each other's mirror places, and one that stands on the
//!   axis with itself, which the lowering holds there. A row's own
//!   contacts, which the rows place, pair with nothing, as a picture's
//!   terminals don't;
//! - two joins with columns, their vias or junctions; for explicit, distinct
//!   pairs of `mirror_y(columns = {a: b})`, two column ends at the cell's top
//!   or bottom edge, their boundary nodes (whose coordinate across the edge
//!   the lowering skips while holding x equal); two free ends, or a free end
//!   and a join with a column, their nodes; two ends of rails where straps
//!   land, the straps' vias there; a point that is its own image, its node
//!   with itself, but a free end, which only another image holds
//!   (`_ends_held`). A wire's end at a left or right edge pairs with nothing.
//!
//! A statement's `about` is two contacts that are each other's images,
//! which the graph holds as pins, as the lowering reads the centre from the
//! pins of its graph, which a picture's bundles' contacts are: of a row of
//! cells, two pins of its halves, or two of a lone cell, a pin of a net
//! and one of its partner net's at each other's mirror places, which the
//! front end offers where nothing else gives the centre. A written
//! `about` on a `half_turn` binds: its sets' first contacts, whatever their
//! numbers, refused at its place where the rows place none or the graph
//! takes one as no pin, and no other centre is searched. Else it is of the
//! first of the statement's candidate sets (`Judged::centres`) that holds a
//! contact whose image, by the rule above, stands in the other, both taken
//! by the graph, as a picture's `_about` takes a bundle and its mate. One
//! whose lines hold no band has its centre across them free (`free`, as
//! `_free_y`). A statement that pairs nodes and has no centre is refused.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::Rect;
use expansion_rust_proto::ledare::stick::{
    AxisHeight, CellPinPairs, FrameFill, PassedPin, RowPair, UnpairedPin,
};
use graph_rust_proto::ledare::routing::{
    Correspondence, HeadPairs, Pair,
    boundary::Side as BoundarySide,
    correspondence::{Axis, Transform},
    node,
    segment::Direction as SegmentDir,
};
use placed_rust_proto::ledare::rows::{Contact, Rows, gap};
use statements_rust_proto::ledare::{Alike, AlikeGap, Statement, statement};
use stick_frontend::Span;
use stick_frontend::variant::{
    AccessExpr, Def, Edge, Half, Id, Line, Part, Place, Point, PortBody, Set, StatementKind,
    Symmetry, SymmetryKind, Variant,
};
use stick_frontend::{DeviceKind, Facts};

use super::opposing::{Link, Mapped, SiteEnd};
use super::{Expander, origin, written};
use crate::contacts::{self, window};
use crate::gaps;
use placed::centroids;

/// What a join made of a point of the symmetry statements: of each contact
/// or gate strap of a set, left to right as placed, what it made there
/// ([`Landed`]); and where it is written.
pub(super) struct Made {
    pub nodes: Vec<Landed>,
    pub range: Span,
    /// Whether any join at this point narrowed pins with `only`/`without`.
    pub filtered: bool,
}

/// What a join made of one contact of a point: its node, `None` where it
/// made a pin on the contact's own metal, which pairs with nothing; the
/// contact's window and layer as placed, a cell's pin's its child's; the
/// contact's name in the placed rows, "" for a point of no contact; and,
/// of a join of two rows' pair that a construction joins (opposing.rs),
/// which of its two joins it is, its node the construction's slot of it, or
/// none of a wire of the two alone.
#[derive(Clone)]
pub(super) struct Landed {
    pub node: Option<String>,
    pub window: Rect,
    pub site_region: Option<physical_interface::Region>,
    pub layer: String,
    pub contact: String,
    pub site: Option<SiteEnd>,
}

/// Failure when resolving an explicit `half_turn(about = ...)` contact set.
enum AboutContactsError {
    /// An `inner`/`outer` part asked for more contacts than placed.
    Part(Part, usize),
    /// A pin or site filter (`only`/`without`/`only_sites`/`without_sites`)
    /// named an unknown or invalid target.
    Filter(String),
}

/// Decodes a placed contact's canonical site region when present and nonempty.
fn contact_region(contact: &Contact) -> Option<physical_interface::Region> {
    contact
        .site_region
        .as_option()
        .and_then(|r| physical_interface::Region::from_proto_normalized(r).ok())
        .filter(|r| !r.is_empty())
}

/// What a join made of `contact`, its node `node`, as placed.
pub(super) fn landed(node: Option<String>, contact: &Contact) -> Landed {
    Landed {
        node,
        window: window(contact),
        site_region: contact_region(contact),
        layer: contacts::layer_of(contact).to_string(),
        contact: contact.name.clone(),
        site: None,
    }
}

/// What a join made of a point of no contact, an end, its node `node`.
pub(super) fn nowhere(node: String) -> Landed {
    Landed {
        node: Some(node),
        window: Rect::default(),
        site_region: None,
        layer: String::new(),
        contact: String::new(),
        site: None,
    }
}

/// How a statement's image of a window stands: about the centre whose x,
/// four times over, is `centre`, at the same height where `level`, as
/// `mirror_x` keeps each line's height, so that a rigid cell's pin, which a
/// quarter turn may stand at another height than the pin mirrored across
/// from it, has as image a window of its own height alone; with the same x
/// under `mirror_y`, where `centre` is `None`; and under `mirror_y` and
/// `half_turn` at any height, their centre's y being no expansion's.
#[derive(Clone, Copy)]
struct Mirror {
    kind: SymmetryKind,
    centre: Option<i64>,
    level: bool,
}

/// Whether two contacts, their windows `a` and `b`, optional canonical site
/// regions `a_reg` and `b_reg`, and layers `x` and `y`, are each other's exact
/// images under `mirror`: on one layer, at each other's mirror places
/// ([`mirrored`]), and—whenever either carries an authored canonical site
/// region—identical as transformed canonical slab regions independent of
/// rectangle subdivision.
fn images(
    a: &Rect,
    a_reg: Option<&physical_interface::Region>,
    x: &str,
    b: &Rect,
    b_reg: Option<&physical_interface::Region>,
    y: &str,
    mirror: Mirror,
) -> bool {
    x == y && mirrored(a, b, mirror) && regions_mirror(a, a_reg, b, b_reg, mirror)
}

/// Whether two contacts' exact canonical regions reflect onto each other under
/// `mirror`. When neither contact carries a canonical site region, the
/// rectangular bounding-window check in [`mirrored`] is already exact.
fn regions_mirror(
    a_win: &Rect,
    a_reg: Option<&physical_interface::Region>,
    b_win: &Rect,
    b_reg: Option<&physical_interface::Region>,
    mirror: Mirror,
) -> bool {
    if a_reg.is_none() && b_reg.is_none() {
        return true;
    }
    let single_a;
    let a_slabs: &[physical_interface::Slab] = match a_reg {
        Some(r) => r.slabs(),
        None => {
            if a_win.x0 >= a_win.x1 || a_win.y0 >= a_win.y1 {
                return false;
            }
            single_a = [physical_interface::Slab {
                x0: a_win.x0,
                x1: a_win.x1,
                y_intervals: vec![physical_interface::YInterval {
                    y0: a_win.y0,
                    y1: a_win.y1,
                }],
            }];
            &single_a
        }
    };
    let single_b;
    let b_slabs: &[physical_interface::Slab] = match b_reg {
        Some(r) => r.slabs(),
        None => {
            if b_win.x0 >= b_win.x1 || b_win.y0 >= b_win.y1 {
                return false;
            }
            single_b = [physical_interface::Slab {
                x0: b_win.x0,
                x1: b_win.x1,
                y_intervals: vec![physical_interface::YInterval {
                    y0: b_win.y0,
                    y1: b_win.y1,
                }],
            }];
            &single_b
        }
    };
    if a_slabs.is_empty() || a_slabs.len() != b_slabs.len() {
        return false;
    }
    let bounds = |slabs: &[physical_interface::Slab]| -> (i128, i128, i128, i128) {
        let x0 = i128::from(slabs[0].x0);
        let x1 = i128::from(slabs[slabs.len() - 1].x1);
        let mut y0 = i128::MAX;
        let mut y1 = i128::MIN;
        for s in slabs {
            if let Some(lo) = s.y_intervals.first() {
                y0 = y0.min(i128::from(lo.y0));
            }
            if let Some(hi) = s.y_intervals.last() {
                y1 = y1.max(i128::from(hi.y1));
            }
        }
        (x0, y0, x1, y1)
    };
    let (ax0, ay0, ax1, ay1) = bounds(a_slabs);
    let (bx0, by0, bx1, by1) = bounds(b_slabs);
    match mirror.kind {
        SymmetryKind::MirrorX => {
            let four_x = mirror.centre.map_or(2 * (ax0 + bx1), i128::from);
            if 2 * (ax0 + bx1) != four_x || 2 * (ax1 + bx0) != four_x || ay0 != by0 || ay1 != by1 {
                return false;
            }
            a_slabs.iter().zip(b_slabs.iter().rev()).all(|(sa, sb)| {
                2 * (i128::from(sa.x0) + i128::from(sb.x1)) == four_x
                    && 2 * (i128::from(sa.x1) + i128::from(sb.x0)) == four_x
                    && sa.y_intervals == sb.y_intervals
            })
        }
        SymmetryKind::MirrorY => {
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
        SymmetryKind::HalfTurn => {
            let four_x = mirror.centre.map_or(2 * (ax0 + bx1), i128::from);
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

/// Whether two contacts' windows `a` and `b` stand at each other's mirror
/// places under `mirror`: across x the same under `mirror_y`, else mirrored
/// about its centre, and at the same height where it is level.
fn mirrored(a: &Rect, b: &Rect, mirror: Mirror) -> bool {
    match mirror.centre {
        None => a.x0 == b.x0 && a.x1 == b.x1,
        Some(four) => {
            2 * (a.x0 + b.x1) == four
                && 2 * (a.x1 + b.x0) == four
                && (!mirror.level || (a.y0 == b.y0 && a.y1 == b.y1))
        }
    }
}

/// A placed cell pin candidate from one side of a paired set, for cell-pin
/// matching (`match_cell_pins`).
struct CellPinCandidate<'a> {
    name: &'a str,
    window: Rect,
    site_region: Option<physical_interface::Region>,
    layer: &'a str,
}

/// Outcome of matching cell pins of two paired sets (`match_cell_pins`):
/// one-to-one matched pairs plus any leftover candidates from stacked buckets
/// (`ps.len() > 1 || qs.len() > 1`) to list in `Expanded.unpaired`.
struct CellPinMatch<'a> {
    paired: Vec<(&'a str, &'a str)>,
    unpaired_a: Vec<(&'a str, &'static str)>,
    unpaired_b: Vec<(&'a str, &'static str)>,
}

/// Matches cell pins of two paired sets one-to-one under `mirror`, never
/// pairing by order and never refusing differing bucket sizes
/// (docs/internal/decisions/routing.md):
///
/// - A bucket with one candidate on each side pairs them directly.
/// - A stacked bucket (`ps.len() > 1 || qs.len() > 1`) pairs `p` with `q` only
///   when the statement's vertical centre `centre_y` (four times the y centre)
///   is validly known in placed coordinates and `q`'s window is the unique
///   exact vertical reflection of `p`'s window about `centre_y` (and vice
///   versa).
/// - Every candidate left without a unique partner is returned in `unpaired_a`
///   / `unpaired_b` so expansion lists it in `Expanded.unpaired`.
fn match_cell_pins<'a>(
    a_pins: &[CellPinCandidate<'a>],
    b_pins: &[CellPinCandidate<'a>],
    mirror: Mirror,
    centre_y: Option<i64>,
    kind: SymmetryKind,
) -> CellPinMatch<'a> {
    type BucketKey<'b> = (&'b str, i64, i64, Option<(i64, i64)>);
    let key_of = |c: &CellPinCandidate<'a>| -> BucketKey<'a> {
        (
            c.layer,
            c.window.x0,
            c.window.x1,
            mirror.level.then_some((c.window.y0, c.window.y1)),
        )
    };
    let mut keys: Vec<BucketKey<'a>> = Vec::new();
    let mut groups: BTreeMap<BucketKey<'a>, Vec<&CellPinCandidate<'a>>> = BTreeMap::new();
    for p in a_pins {
        if p.name.is_empty() {
            continue;
        }
        let k = key_of(p);
        groups
            .entry(k)
            .or_insert_with(|| {
                keys.push(k);
                Vec::new()
            })
            .push(p);
    }
    let mut out = CellPinMatch {
        paired: Vec::new(),
        unpaired_a: Vec::new(),
        unpaired_b: Vec::new(),
    };
    for key in keys {
        let ps = &groups[&key];
        let qs: Vec<&CellPinCandidate<'a>> = b_pins
            .iter()
            .filter(|q| {
                !q.name.is_empty()
                    && ps[0].layer == q.layer
                    && mirrored(&ps[0].window, &q.window, mirror)
            })
            .collect();
        if qs.is_empty() {
            continue;
        }
        if ps.len() == 1 && qs.len() == 1 {
            if images(
                &ps[0].window,
                ps[0].site_region.as_ref(),
                ps[0].layer,
                &qs[0].window,
                qs[0].site_region.as_ref(),
                qs[0].layer,
                mirror,
            ) {
                out.paired.push((ps[0].name, qs[0].name));
            }
            continue;
        }
        if mirror.level {
            let mut p_hits: Vec<Vec<usize>> = Vec::with_capacity(ps.len());
            let mut q_hit_counts: Vec<usize> = vec![0; qs.len()];
            for p in ps {
                let hits: Vec<usize> = qs
                    .iter()
                    .enumerate()
                    .filter_map(|(j, q)| {
                        images(
                            &p.window,
                            p.site_region.as_ref(),
                            p.layer,
                            &q.window,
                            q.site_region.as_ref(),
                            q.layer,
                            mirror,
                        )
                        .then_some(j)
                    })
                    .collect();
                for &j in &hits {
                    q_hit_counts[j] += 1;
                }
                p_hits.push(hits);
            }
            let mut q_paired: Vec<bool> = vec![false; qs.len()];
            const SAME_WINDOW: &str = "multiple pins share its layer and window";
            for (i, p) in ps.iter().enumerate() {
                match p_hits[i].as_slice() {
                    [j] if q_hit_counts[*j] == 1 => {
                        out.paired.push((p.name, qs[*j].name));
                        q_paired[*j] = true;
                    }
                    [] => {}
                    _ => out.unpaired_a.push((p.name, SAME_WINDOW)),
                }
            }
            for (j, q) in qs.iter().enumerate() {
                if !q_paired[j] && q_hit_counts[j] > 0 {
                    out.unpaired_b.push((q.name, SAME_WINDOW));
                }
            }
            continue;
        }
        let Some(four_y) = centre_y else {
            let reason = match kind {
                SymmetryKind::HalfTurn => {
                    "multiple pins share its layer and mirrored x interval, and the half_turn's \
                     vertical centre is unknown at expansion (write `about` with contacts on \
                     these two rows to give it)"
                }
                SymmetryKind::MirrorY => {
                    "multiple pins share its layer and x interval, and a mirror_y's vertical \
                     centre is unknown at expansion"
                }
                SymmetryKind::MirrorX => "multiple pins share its layer and window",
            };
            let mut q_has_match: Vec<bool> = vec![false; qs.len()];
            for p in ps {
                let mut matched = false;
                for (j, q) in qs.iter().enumerate() {
                    if images(
                        &p.window,
                        p.site_region.as_ref(),
                        p.layer,
                        &q.window,
                        q.site_region.as_ref(),
                        q.layer,
                        mirror,
                    ) {
                        matched = true;
                        q_has_match[j] = true;
                    }
                }
                if matched {
                    out.unpaired_a.push((p.name, reason));
                }
            }
            for (j, q) in qs.iter().enumerate() {
                if q_has_match[j] {
                    out.unpaired_b.push((q.name, reason));
                }
            }
            continue;
        };
        let y_mirrors = |p: &Rect, q: &Rect| -> bool {
            2 * (p.y0 + q.y1) == four_y && 2 * (p.y1 + q.y0) == four_y
        };
        let mut p_hits: Vec<Vec<usize>> = Vec::with_capacity(ps.len());
        let mut q_hit_counts: Vec<usize> = vec![0; qs.len()];
        for p in ps {
            let hits: Vec<usize> = qs
                .iter()
                .enumerate()
                .filter_map(|(j, q)| {
                    (y_mirrors(&p.window, &q.window)
                        && images(
                            &p.window,
                            p.site_region.as_ref(),
                            p.layer,
                            &q.window,
                            q.site_region.as_ref(),
                            q.layer,
                            mirror,
                        ))
                    .then_some(j)
                })
                .collect();
            for &j in &hits {
                q_hit_counts[j] += 1;
            }
            p_hits.push(hits);
        }
        let mut q_paired: Vec<bool> = vec![false; qs.len()];
        const DUP_REFLECTED: &str = "multiple pins share its layer and exact reflected window";
        for (i, p) in ps.iter().enumerate() {
            match p_hits[i].as_slice() {
                [j] if q_hit_counts[*j] == 1 => {
                    out.paired.push((p.name, qs[*j].name));
                    q_paired[*j] = true;
                }
                [] => out.unpaired_a.push((p.name, "")),
                _ => out.unpaired_a.push((p.name, DUP_REFLECTED)),
            }
        }
        for (j, q) in qs.iter().enumerate() {
            if !q_paired[j] {
                let reason = if q_hit_counts[j] == 0 {
                    ""
                } else {
                    DUP_REFLECTED
                };
                out.unpaired_b.push((q.name, reason));
            }
        }
    }
    out
}

/// Whether `p` and `q` admit a one-to-one pairing where every contact of `p`
/// maps to a distinct mirror image in `q` under `mirror`.
fn contacts_have_bijective_images(p: &[&Contact], q: &[&Contact], mirror: Mirror) -> bool {
    if p.len() != q.len() {
        return false;
    }
    let n = p.len();
    if n == 0 {
        return true;
    }
    let p_regs: Vec<_> = p.iter().map(|c| contact_region(c)).collect();
    let q_regs: Vec<_> = q.iter().map(|d| contact_region(d)).collect();
    let adj: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            let pw = window(p[i]);
            let pl = contacts::layer_of(p[i]);
            (0..n)
                .filter(|&j| {
                    images(
                        &pw,
                        p_regs[i].as_ref(),
                        pl,
                        &window(q[j]),
                        q_regs[j].as_ref(),
                        contacts::layer_of(q[j]),
                        mirror,
                    )
                })
                .collect()
        })
        .collect();
    fn augment(
        u: usize,
        adj: &[Vec<usize>],
        matched_q: &mut [Option<usize>],
        seen: &mut [bool],
    ) -> bool {
        for &v in &adj[u] {
            if seen[v] {
                continue;
            }
            seen[v] = true;
            if matched_q[v].is_none() || augment(matched_q[v].unwrap(), adj, matched_q, seen) {
                matched_q[v] = Some(u);
                return true;
            }
        }
        false
    }
    let mut matched_q: Vec<Option<usize>> = vec![None; n];
    for u in 0..n {
        let mut seen = vec![false; n];
        if !augment(u, &adj, &mut matched_q, &mut seen) {
            return false;
        }
    }
    true
}

/// The window that `mirror` makes the image of window `a`: across x the
/// same under `mirror_y`, else mirrored about its centre.
fn image_window(a: &Rect, mirror: Mirror) -> Rect {
    let mut image = a.clone();
    if let Some(four) = mirror.centre {
        image.x0 = four / 2 - a.x1;
        image.x1 = four / 2 - a.x0;
    }
    image
}

/// What a statement pairs on the placed rows ([`Expander::pairs`]).
struct Paired {
    /// The nodes that it pairs, each pair once, in the order of its points.
    pairs: Vec<(String, String)>,
    /// The rows' heads that it pairs, by their pins, each pair once: the
    /// gate straps of two sets of gate straps that it pairs, on a row's own
    /// line or on a track, each with the image set's at its mirror place as
    /// placed, whatever joins take them (graph.proto's `HeadPairs`).
    heads: Vec<(String, String)>,
    /// The rows of cells' pins that it pairs, by their contact names, each
    /// distinct pair once: of two sets of rows of cells that it pairs, each
    /// pin with the image set's at its mirror place on its layer as placed,
    /// whether joined through a via, on its own metal, or passed through
    /// (expansion.proto's `CellPinPairs`).
    cell_pins: Vec<(String, String)>,
    /// Of each contact that it maps to one at its mirror place, where either
    /// is one of a pair's joins, which each is and its node (opposing.rs).
    links: Vec<(Mapped, Mapped)>,
    /// The first two sets that the front end pairs whose contacts pair
    /// none as placed, if any, which says why a statement that pairs no
    /// node pairs none.
    missed: Option<Missed>,
}

/// Whether statement `s` of `variant`, which pairs no node on the placed
/// rows, would hold nothing, which the expansion refuses unless it lists a
/// cell's pin without an image ([`Expander::refuse_idle`]): the front end
/// gives its points images, so it isn't one that a variant's `when` leaves
/// with no point, which is accepted; it holds no point that is its own
/// image; and it doesn't itself ask for its frame's fill mirrored top to
/// bottom ([`marks_fill`]), as a `mirror_y` without `within` does in any
/// frame: one with `within` beside one that marks it marks nothing, and is
/// refused as any other. As the front end refuses a statement that pairs none
/// in the text (decisions/routing.md, "Everything in a stick diagram is
/// written out, ...").
fn idle(s: &Symmetry) -> bool {
    let images = &s.judged.images;
    let own = images.iter().any(|(a, b)| a == b);
    !images.is_empty() && !own && !marks_fill(s)
}

/// Two sets that the front end pairs whose contacts pair none as placed:
/// the first set's first contact that makes a node, the window at its
/// mirror place, the image set's net and its contacts.
struct Missed {
    contact: Landed,
    image: Rect,
    net: String,
    others: Vec<Landed>,
}

/// Why statement `s`, whose points the front end pairs, pairs no node on
/// the placed rows; with, where two sets that it pairs have contacts whose
/// mirror places hold no contact of the partner net, the first such,
/// `missed`, which is the placement's evidence. Without it, its points make
/// no two nodes that a correspondence holds, as a row's own contacts, which
/// the rows place, don't, nor a contact on its own metal whose image does
/// stand at its mirror place, and no reason of the placement's is claimed.
fn placed_pairs_none(s: &Symmetry, missed: Option<Missed>) -> String {
    let word = s.kind.word();
    let n = s.judged.images.len();
    let mut said = format!(
        "this {word} pairs no node as the rows are placed, though the text gives its points {n} \
         image{}, so it would hold nothing",
        if n == 1 { "" } else { "s" }
    );
    match missed {
        Some(m) => {
            let at = |r: &Rect| format!("{}…{} nm", r.x0, r.x1);
            let others: Vec<String> = m
                .others
                .iter()
                .map(|q| {
                    let layer = if q.layer == m.contact.layer {
                        String::new()
                    } else {
                        format!(" on {}", q.layer)
                    };
                    format!("`{}` at {}{layer}", q.contact, at(&q.window))
                })
                .collect();
            let others = if others.is_empty() {
                "none".to_string()
            } else {
                others.join(", ")
            };
            said.push_str(&format!(
                ": no point of the partner net stands at a mirror place, as the rows place \
                 them: `{}` at {} on {} has its mirror place at {}, where no contact of {:?} \
                 stands ({others}); state it over points whose contacts the rows place at \
                 mirror places, or drop it",
                m.contact.contact,
                at(&m.contact.window),
                m.contact.layer,
                at(&m.image),
                m.net,
            ));
        }
        None => said.push_str(
            ": no two of the points that it pairs make nodes that a correspondence holds, as a \
             row's own contacts, and a contact that a wire takes on its own metal, make none; \
             state it over points that wires, straps or columns join through vias, or drop it",
        ),
    }
    said
}

/// A row of cells' pin, `contact` by its name in the placed rows
/// (`<row>.<instance>.<port>`, its port's pin `.k` among several), of
/// `net`, in the diagram's words: its instance's port, its net and its row.
fn pin_words(contact: &str, net: &str) -> String {
    let mut parts = contact.splitn(3, '.');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(row), Some(instance), Some(port)) => {
            format!("{instance}'s pin {port}, of {net:?}, in `{row}`")
        }
        _ => format!("{contact}, of {net:?}"),
    }
}

/// Whether the variant asks for its fill to be mirrored across the drawn box's
/// middle row as well as across its axis (expansion.proto's
/// `Expanded.top_to_bottom`, copied to `Cell.top_to_bottom`): a layout of one
/// frame, one of whose symmetry statements is a `mirror_y` without `within`.
/// A layout of several frames never sets it, and says it of each frame
/// instead ([`Expander::frame_fills`]). Nothing checks the drawn geometry
/// against the flag; it suits a drawing that is its own image top to bottom or
/// by a half turn.
pub(super) fn top_to_bottom(variant: &Variant) -> bool {
    variant.frames.len() == 1
        && variant
            .frames
            .iter()
            .flat_map(|&frame| &variant.frame(frame).symmetry)
            .any(marks_fill)
}

/// Whether statement `s` asks for its frame's fill mirrored top to bottom: a
/// `mirror_y` without `within`, in any frame, which speaks of its whole frame
/// ([`top_to_bottom`] of a layout of one frame, [`Expander::frame_fills`] of
/// several). One with `within` marks nothing.
fn marks_fill(s: &Symmetry) -> bool {
    s.kind == SymmetryKind::MirrorY && s.within.is_none()
}

/// Whether a band defined as `def` is a row whose pairs a statement's lines
/// make row images, as `DeclaredFrame.images` holds them: a row of a
/// capacitor, of capacitor units or of resistors.
fn imaged_row(def: &Def) -> bool {
    matches!(
        def,
        Def::Capacitors(_) | Def::CapacitorUnits(_) | Def::Resistors(_)
    )
}

/// Why the gaps that a statement keeps images are held equal, which the
/// sign-off table lists.
const ALIKE_WHY: &str = "the diagram's symmetry statements keep the gaps each other's images";

impl Expander<'_> {
    /// Records what a join made of `point`, a node for each of its contacts
    /// in turn; the first join that makes it holds it, except that separate
    /// joins where at least one is filtered (`only`/`without`/`only_sites`/
    /// `without_sites`) and their contacts are disjoint (for example, an
    /// unfiltered default-site join and an `only_sites` optional-site join)
    /// contribute each contact once so symmetry compares every taken pin.
    pub(super) fn made_point(&mut self, point: Point, landed: Landed, range: Span, filtered: bool) {
        let made = self.points.entry(point).or_insert_with(|| Made {
            nodes: Vec::new(),
            range,
            filtered: false,
        });
        let merge_disjoint = (made.filtered || filtered)
            && !landed.contact.is_empty()
            && !made.nodes.iter().any(|n| n.contact == landed.contact);
        if made.range == range || merge_disjoint {
            made.nodes.push(landed);
            made.filtered |= filtered;
        }
    }

    /// The node of `point`, of one node: its column's station there, its
    /// column's top or bottom boundary node for an explicit, distinct pair of
    /// `mirror_y(columns = ...)`, or what its join made.
    fn node_at(&self, s: &Symmetry, point: &Point) -> Option<String> {
        match (&point.line, &point.place) {
            (Line::Line(line), Place::Column(column)) => {
                let name = &self.stations.get(&(*column, *line))?.name;
                self.made.contains(name).then(|| name.clone())
            }
            (Line::Edge(edge @ (Edge::Top | Edge::Bottom)), Place::Column(column))
                if s.kind == SymmetryKind::MirrorY
                    && s.column(*column).is_some_and(|other| other != *column) =>
            {
                let name = format!("{}.{}", self.label(*column), edge);
                self.has_node(&name).then_some(name)
            }
            (Line::Edge(_), _) | (_, Place::Edge(_)) => None,
            _ => self.points.get(point)?.nodes.first()?.node.clone(),
        }
    }

    /// The name of frame `frame` among several, as the rows' declarations
    /// name it: its label, else its top labelled band's, which the index
    /// gives too (`FrameIndex.name`).
    pub(super) fn frame_name(&self, frame: Id) -> String {
        let variant = self.variant;
        variant.thing(frame).label.clone().unwrap_or_else(|| {
            gaps::bands(variant, frame)
                .into_iter()
                .find_map(|band| variant.thing(band).label.clone())
                .unwrap_or_default()
        })
    }

    /// Of a layout of several frames, what each frame's statements ask of its
    /// fill (`Expanded.frame_fills`), frames left to right: whether a
    /// `mirror_x` without `within` states its wiring mirrored about its axis,
    /// and, of each `mirror_y` without `within` ([`marks_fill`]), what the
    /// drawing reads its axis height from ([`Self::axis_height`]). None of a
    /// layout of one frame, which asks it of the whole cell
    /// ([`top_to_bottom`]).
    pub(super) fn frame_fills(&self) -> Vec<FrameFill> {
        let variant = self.variant;
        if variant.frames.len() < 2 {
            return Vec::new();
        }
        (variant.frames.iter())
            .map(|&frame| {
                let name = self.frame_name(frame);
                let statements = &variant.frame(frame).symmetry;
                FrameFill {
                    left_to_right: (statements.iter())
                        .any(|s| s.kind == SymmetryKind::MirrorX && s.within.is_none()),
                    top_to_bottom: (statements.iter())
                        .filter(|s| marks_fill(s))
                        .map(|s| self.axis_height(frame, &name, s))
                        .collect(),
                    frame: name,
                    ..Default::default()
                }
            })
            .collect()
    }

    /// What establishes the axis height of `s`, a `mirror_y` without `within`
    /// of frame `frame`, named `name`, which the expansion alone knows: its
    /// correspondence, where it writes one; each rail, a tap row, that its
    /// lines make their own image, the middle band of an odd number
    /// (`Judged.lines`), but a resistors' or a diodes' body, which is no row;
    /// and each two of its rows of a capacitor that its lines make each
    /// other's images, a row that is its own image among them, its own of
    /// `DeclaredFrame.images`. Each row by its label, its name in the placed
    /// rows.
    pub(super) fn axis_height(&self, frame: Id, name: &str, s: &Symmetry) -> AxisHeight {
        let variant = self.variant;
        let bodies: BTreeSet<Id> = (variant.frame(frame).rows.iter())
            .filter_map(|&id| match &variant.thing(id).def {
                Def::Resistors(row) => Some(row.body),
                Def::Diodes(row) => Some(row.body),
                _ => None,
            })
            .collect();
        let label = |id: Id| variant.thing(id).label.clone();
        let rails = (s.judged.lines.iter())
            .filter(|(a, b)| a == b && !bodies.contains(a))
            .filter(|(a, _)| matches!(variant.thing(*a).def, Def::Rail(_)))
            .filter_map(|(a, _)| label(*a))
            .collect();
        let images = (s.judged.lines.iter())
            .filter(|(a, b)| {
                imaged_row(&variant.thing(*a).def) && imaged_row(&variant.thing(*b).def)
            })
            .filter_map(|(a, b)| {
                Some(RowPair {
                    upper: label(*a)?,
                    lower: label(*b)?,
                    ..Default::default()
                })
            })
            .collect();
        let statement = format!("{name}.{}", s.text);
        AxisHeight {
            correspondence: if self.paired.contains(&s.range) {
                statement.clone()
            } else {
                String::new()
            },
            statement,
            start: s.range.start,
            end: s.range.end,
            rails,
            images,
            cells: s.axis_cells.and_then(label).into_iter().collect(),
            ..Default::default()
        }
    }

    /// Of a layout of one frame, each `mirror_y` without `within`
    /// ([`marks_fill`]) with what establishes its axis height
    /// (`Expanded.top_to_bottom_axes`), as [`Self::frame_fills`] says it of
    /// each frame among several, its correspondence named as one frame's
    /// statement names it, by its text: what a subcell's own drawing reads
    /// to record the height about which it is its own image. None of a
    /// layout of several frames.
    pub(super) fn top_to_bottom_axes(&self) -> Vec<AxisHeight> {
        let variant = self.variant;
        let [frame] = variant.frames.as_slice() else {
            return Vec::new();
        };
        (variant.frame(*frame).symmetry.iter())
            .filter(|s| marks_fill(s))
            .map(|s| {
                let named = self.axis_height(*frame, "", s);
                AxisHeight {
                    statement: s.text.clone(),
                    correspondence: if named.correspondence.is_empty() {
                        String::new()
                    } else {
                        s.text.clone()
                    },
                    ..named
                }
            })
            .collect()
    }

    /// Each statement's correspondence, in the order of the text.
    pub(super) fn correspond(&mut self) {
        let variant = self.variant;
        let several = variant.frames.len() > 1;
        // Whether a gate join states the cuts of the heads that it lands on.
        let states_heads = written::gate_joins(variant)
            .iter()
            .any(|g| g.head_cuts.is_some());
        for &frame in &variant.frames {
            struct Built<'a> {
                s: &'a Symmetry,
                name: String,
                pairs: Vec<(String, String)>,
                links: Vec<(Mapped, Mapped)>,
            }
            let mut built: Vec<Built<'_>> = Vec::new();
            let mut mirror_x_pairs: Vec<(String, String)> = Vec::new();
            for s in &variant.frame(frame).symmetry {
                let name = if several {
                    format!("{}.{}", self.frame_name(frame), s.text)
                } else {
                    s.text.clone()
                };
                // A written `about`'s parts are checked before anything is
                // paired, so that one is refused where the statement pairs
                // nothing too, or a variant's `when` leaves it nothing.
                if !self.about_parts(s) {
                    continue;
                }
                // A written `about` places the centre across the columns
                // that the contacts' images are mirrored about.
                let written = self.written_about(s);
                let centre = written
                    .as_ref()
                    .map(|(a, b)| window(a).x0 + window(a).x1 + window(b).x0 + window(b).x1);
                self.over_images(s, centre);
                let Paired {
                    pairs,
                    heads,
                    cell_pins,
                    links,
                    missed,
                } = self.pairs(s, centre, &name);
                // The heads that it pairs, where a join states a head's cuts,
                // which the drawing step compares (draw/lowering.rs,
                // `heads_paired`), written before anything below can pass the
                // statement over: whether or not it pairs a node, so makes a
                // correspondence, as one that asks only for mirrored fill
                // pairs none; none where no join states a head's cuts, so
                // that a diagram that states none writes the graph that it
                // wrote before.
                if states_heads && !heads.is_empty() {
                    self.graph.head_pairs.push(HeadPairs {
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
                // The rows of cells' pins that it pairs, written before
                // anything below can pass the statement over, whether or not
                // it pairs a routing node: the drawing step compares the
                // placed cells' stated cut choices across them
                // (draw/cell_cuts.rs).
                if !cell_pins.is_empty() {
                    self.cell_pin_pairs.push(CellPinPairs {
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
                // Refused once every pin that it lists is in, after the
                // passed pins' ([`Self::refuse_idle`]); one that pairs a
                // pair's join, which a wire of the two alone makes no node
                // of, pairs it by the constructions' images.
                if pairs.is_empty() && links.is_empty() {
                    if idle(s) {
                        self.idle
                            .push((name, s.range, placed_pairs_none(s, missed)));
                    }
                    continue;
                }
                if s.kind == SymmetryKind::MirrorX {
                    mirror_x_pairs.extend(pairs.iter().cloned());
                }
                built.push(Built {
                    s,
                    name,
                    pairs,
                    links,
                });
            }
            for Built {
                s,
                name,
                mut pairs,
                links,
            } in built
            {
                if s.kind == SymmetryKind::MirrorY
                    && s.judged.free
                    && let Some(about_track) = s.about_track
                    && !self.anchor_about_track(s, about_track, &mut pairs, &mirror_x_pairs)
                {
                    continue;
                }
                let before = self.diagnostics.len();
                let found = self.about(s, &name).or_else(|| {
                    (s.kind == SymmetryKind::MirrorY && s.judged.free)
                        .then(|| self.free_mirror_y_about(frame))
                        .flatten()
                });
                // A written `about` that can't give it is refused at its
                // place, which says why.
                if found.is_none() && self.diagnostics.len() > before {
                    continue;
                }
                let Some(about) = found else {
                    let rows = if s.kind == SymmetryKind::MirrorX || s.judged.free {
                        ", nor its frame's rows' halves"
                    } else {
                        ""
                    };
                    self.fail(
                        s.range,
                        format!(
                            "this {} pairs points but has no centre, which two contacts that \
                             stand at each other's mirror places give, of sets that are each \
                             other's images, where the graph takes both: its points hold \
                             none{rows}",
                            s.kind.word()
                        ),
                    );
                    continue;
                };
                if !self.claim(&name, s.range) {
                    continue;
                }
                let transform = match s.kind {
                    SymmetryKind::MirrorX => Transform::MIRROR_X,
                    SymmetryKind::MirrorY => Transform::MIRROR_Y,
                    SymmetryKind::HalfTurn => Transform::HALF_TURN,
                };
                let pair = |(first, second): (String, String)| Pair {
                    first,
                    second,
                    ..Default::default()
                };
                self.graph.correspondences.push(Correspondence {
                    name: name.clone(),
                    pairs: pairs.into_iter().map(pair).collect(),
                    about: MessageField::some(pair(about)),
                    transform: EnumValue::from(transform),
                    free: if s.judged.free {
                        vec![EnumValue::from(Axis::Y)]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                });
                let what = if several {
                    format!(
                        "the correspondence of a {} of {}",
                        s.kind.word(),
                        variant.name(frame)
                    )
                } else {
                    format!("the correspondence of a {}", s.kind.word())
                };
                self.correspondences.push(origin(&name, s.range, what));
                self.paired.insert(s.range);
                self.site_links.extend(links.into_iter().map(|(a, b)| Link {
                    correspondence: name.clone(),
                    range: s.range,
                    transform,
                    a,
                    b,
                }));
            }
        }
    }

    /// The nodes that `s` pairs, each pair once, in the order of its
    /// points, two sets' contacts by where they stand: mirrored about
    /// `centre`, a written `about`'s x four times over, or else its frame's
    /// axis, under `mirror_x` and `half_turn`. A row of cells' pin, or a
    /// row of capacitor units' terminal, of such a set that has no image
    /// there is listed under `name`, the statement's correspondence's
    /// (`Expanded.unpaired`), as the front end, which pairs the sets, can't
    /// see it ([`Paired`]).
    fn pairs(&mut self, s: &Symmetry, centre: Option<i64>, name: &str) -> Paired {
        let mut pairs: Vec<(String, String)> = Vec::new();
        let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
        let mut push = |a: String, b: String| {
            let key = if a <= b {
                (a.clone(), b.clone())
            } else {
                (b.clone(), a.clone())
            };
            if seen.insert(key) {
                pairs.push((a, b));
            }
        };
        let mut heads: Vec<(String, String)> = Vec::new();
        let mut heads_seen: BTreeSet<(String, String)> = BTreeSet::new();
        let mut cell_pins: Vec<(String, String)> = Vec::new();
        let mut cell_pins_seen: BTreeSet<(String, String)> = BTreeSet::new();
        let mut push_cell_pin = |first: &str, second: &str| {
            if first.is_empty() || second.is_empty() || first == second {
                return;
            }
            let key = if first <= second {
                (first.to_string(), second.to_string())
            } else {
                (second.to_string(), first.to_string())
            };
            if cell_pins_seen.insert(key) {
                cell_pins.push((first.to_string(), second.to_string()));
            }
        };
        // Each pin without an image, its net, what takes it, and an optional
        // reason (for stacked pins whose vertical centre is unknown at expansion).
        let mut unpaired: Vec<(String, String, Span, &'static str)> = Vec::new();
        let mut missed: Option<Missed> = None;
        let mut links: Vec<(Mapped, Mapped)> = Vec::new();
        // Reconcile whole-row and track-level cell-pin matches across the entire
        // statement before emitting `cell_pin_pairs`, routing `pairs`, and
        // `Expanded.unpaired`:
        // 1. When a cell-set pair has filtered track joins and neither an
        //    unfiltered join nor `pass_through`, the unrouted whole-row entry
        //    must not pull in unreferenced default sites (only unrouted
        //    explicitly authored exports participate).
        // 2. Across all entries of `s`, every cell pin may hold at most one
        //    symmetry partner and cannot be simultaneously paired and unpaired.
        let is_cell_band = |band: Id| matches!(self.variant.thing(band).def, Def::Cells(_));
        type CellSetKey = (Id, Option<Half>, String);
        let cell_set_key = |set: &Set| -> CellSetKey {
            (self.lines.band(set.of.band), set.of.half, set.net.clone())
        };
        let canonical_set_pair = |a: &CellSetKey, b: &CellSetKey| -> (CellSetKey, CellSetKey) {
            if a <= b {
                (a.clone(), b.clone())
            } else {
                (b.clone(), a.clone())
            }
        };
        #[derive(Default)]
        struct CellSetPairUsage {
            has_filtered_routed: bool,
            has_unfiltered_routed: bool,
            has_pass_through: bool,
        }
        let mut set_pair_usage: BTreeMap<(CellSetKey, CellSetKey), CellSetPairUsage> =
            BTreeMap::new();
        let mut routed_contacts_by_set: BTreeMap<CellSetKey, BTreeSet<String>> = BTreeMap::new();
        for (a, b) in &s.judged.images {
            let (Place::Set(set), Place::Set(other)) = (&a.place, &b.place) else {
                continue;
            };
            let band_a = self.lines.band(set.of.band);
            let band_b = self.lines.band(other.of.band);
            if !is_cell_band(band_a) || !is_cell_band(band_b) {
                continue;
            }
            let key_a = cell_set_key(set);
            let key_b = cell_set_key(other);
            let usage = set_pair_usage
                .entry(canonical_set_pair(&key_a, &key_b))
                .or_default();
            if self.has_pass_through_statement(band_a, &set.net)
                || self.has_pass_through_statement(band_b, &other.net)
            {
                usage.has_pass_through = true;
            }
            for (pt, set_key) in [(a, &key_a), (b, &key_b)] {
                if let Some(made) = self.points.get(pt) {
                    if made.filtered {
                        usage.has_filtered_routed = true;
                    } else {
                        usage.has_unfiltered_routed = true;
                    }
                    let routed = routed_contacts_by_set.entry(set_key.clone()).or_default();
                    for node in &made.nodes {
                        if !node.contact.is_empty() {
                            routed.insert(node.contact.clone());
                        }
                    }
                }
            }
        }
        struct EntryCellMatch {
            paired: Vec<(String, String)>,
            unpaired: Vec<(String, String, Span, &'static str)>,
            net_a: String,
            net_b: String,
            range_a: Span,
            range_b: Span,
        }
        let mut entry_matches: Vec<Option<EntryCellMatch>> =
            Vec::with_capacity(s.judged.images.len());
        let mut extra_export_matches: Vec<EntryCellMatch> = Vec::new();
        for (a, b) in &s.judged.images {
            let (Place::Set(set), Place::Set(other)) = (&a.place, &b.place) else {
                entry_matches.push(None);
                continue;
            };
            let band_a = self.lines.band(set.of.band);
            let band_b = self.lines.band(other.of.band);
            if !is_cell_band(band_a) || !is_cell_band(band_b) {
                entry_matches.push(None);
                continue;
            }
            let mirror = Mirror {
                kind: s.kind,
                centre: if s.kind.swaps_x() {
                    centre.or_else(|| self.axis(set).map(|axis| 4 * axis))
                } else {
                    None
                },
                level: s.kind == SymmetryKind::MirrorX,
            };
            let centre_y = self.written_centre_y(s, band_a, band_b);
            let is_row_line =
                a.line == Line::Line(set.of.band) && b.line == Line::Line(other.of.band);
            let point_a = self.points.get(a);
            let point_b = self.points.get(b);
            let key_a = cell_set_key(set);
            let key_b = cell_set_key(other);
            let usage = &set_pair_usage[&canonical_set_pair(&key_a, &key_b)];
            let match_unrouted_exports = || -> Option<EntryCellMatch> {
                let exp_a = self.authored_exported_contacts(band_a, &set.net, set.of.half);
                let exp_b = self.authored_exported_contacts(band_b, &other.net, other.of.half);
                let routed_a = routed_contacts_by_set.get(&key_a);
                let routed_b = routed_contacts_by_set.get(&key_b);
                let unrouted_a: Vec<&Contact> = exp_a
                    .into_iter()
                    .filter(|c| !routed_a.is_some_and(|r| r.contains(&c.name)))
                    .collect();
                let unrouted_b: Vec<&Contact> = exp_b
                    .into_iter()
                    .filter(|c| !routed_b.is_some_and(|r| r.contains(&c.name)))
                    .collect();
                if unrouted_a.is_empty() && unrouted_b.is_empty() {
                    return None;
                }
                let a_cands: Vec<CellPinCandidate<'_>> = unrouted_a
                    .iter()
                    .map(|p| CellPinCandidate {
                        name: p.name.as_str(),
                        window: window(p),
                        site_region: contact_region(p),
                        layer: contacts::layer_of(p),
                    })
                    .collect();
                let b_cands: Vec<CellPinCandidate<'_>> = unrouted_b
                    .iter()
                    .map(|q| CellPinCandidate {
                        name: q.name.as_str(),
                        window: window(q),
                        site_region: contact_region(q),
                        layer: contacts::layer_of(q),
                    })
                    .collect();
                let found = match_cell_pins(&a_cands, &b_cands, mirror, centre_y, s.kind);
                let paired_a: BTreeSet<&str> = found.paired.iter().map(|(p, _)| *p).collect();
                let paired_b: BTreeSet<&str> = found.paired.iter().map(|(_, q)| *q).collect();
                let mut seen_unpaired_a: BTreeSet<&str> = BTreeSet::new();
                let mut seen_unpaired_b: BTreeSet<&str> = BTreeSet::new();
                let mut entry_unpaired = Vec::new();
                for (p, reason) in found.unpaired_a {
                    seen_unpaired_a.insert(p);
                    let contact = unrouted_a.iter().find(|c| c.name == p).copied();
                    let range = self
                        .pass_through_span(band_a, &set.net, contact)
                        .unwrap_or(s.range);
                    entry_unpaired.push((p.to_string(), set.net.clone(), range, reason));
                }
                for (q, reason) in found.unpaired_b {
                    seen_unpaired_b.insert(q);
                    let contact = unrouted_b.iter().find(|c| c.name == q).copied();
                    let range = self
                        .pass_through_span(band_b, &other.net, contact)
                        .unwrap_or(s.range);
                    entry_unpaired.push((q.to_string(), other.net.clone(), range, reason));
                }
                for c in &unrouted_a {
                    if !c.name.is_empty()
                        && !paired_a.contains(c.name.as_str())
                        && !seen_unpaired_a.contains(c.name.as_str())
                    {
                        let range = self
                            .pass_through_span(band_a, &set.net, Some(c))
                            .unwrap_or(s.range);
                        entry_unpaired.push((c.name.clone(), set.net.clone(), range, ""));
                    }
                }
                for c in &unrouted_b {
                    if !c.name.is_empty()
                        && !paired_b.contains(c.name.as_str())
                        && !seen_unpaired_b.contains(c.name.as_str())
                    {
                        let range = self
                            .pass_through_span(band_b, &other.net, Some(c))
                            .unwrap_or(s.range);
                        entry_unpaired.push((c.name.clone(), other.net.clone(), range, ""));
                    }
                }
                Some(EntryCellMatch {
                    paired: found
                        .paired
                        .into_iter()
                        .map(|(p, q)| (p.to_string(), q.to_string()))
                        .collect(),
                    unpaired: entry_unpaired,
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: self
                        .pass_through_span(band_a, &set.net, None)
                        .unwrap_or(s.range),
                    range_b: self
                        .pass_through_span(band_b, &other.net, None)
                        .unwrap_or(s.range),
                })
            };
            let entry = if is_row_line && point_a.is_none() && point_b.is_none() {
                if usage.has_filtered_routed
                    && !usage.has_unfiltered_routed
                    && !usage.has_pass_through
                {
                    match_unrouted_exports()
                } else {
                    let ours = self.contacts_for_cell_pin_match(set);
                    let theirs = self.contacts_for_cell_pin_match(other);
                    let a_cands: Vec<CellPinCandidate<'_>> = ours
                        .iter()
                        .map(|p| CellPinCandidate {
                            name: p.name.as_str(),
                            window: window(p),
                            site_region: contact_region(p),
                            layer: contacts::layer_of(p),
                        })
                        .collect();
                    let b_cands: Vec<CellPinCandidate<'_>> = theirs
                        .iter()
                        .map(|q| CellPinCandidate {
                            name: q.name.as_str(),
                            window: window(q),
                            site_region: contact_region(q),
                            layer: contacts::layer_of(q),
                        })
                        .collect();
                    let found = match_cell_pins(&a_cands, &b_cands, mirror, centre_y, s.kind);
                    let mut entry_unpaired = Vec::new();
                    for (p, reason) in found.unpaired_a {
                        let contact = ours.iter().find(|c| c.name == p).copied();
                        let range = self
                            .pass_through_span(band_a, &set.net, contact)
                            .unwrap_or(s.range);
                        entry_unpaired.push((p.to_string(), set.net.clone(), range, reason));
                    }
                    for (q, reason) in found.unpaired_b {
                        let contact = theirs.iter().find(|c| c.name == q).copied();
                        let range = self
                            .pass_through_span(band_b, &other.net, contact)
                            .unwrap_or(s.range);
                        entry_unpaired.push((q.to_string(), other.net.clone(), range, reason));
                    }
                    Some(EntryCellMatch {
                        paired: found
                            .paired
                            .into_iter()
                            .map(|(p, q)| (p.to_string(), q.to_string()))
                            .collect(),
                        unpaired: entry_unpaired,
                        net_a: set.net.clone(),
                        net_b: other.net.clone(),
                        range_a: self
                            .pass_through_span(band_a, &set.net, None)
                            .unwrap_or(s.range),
                        range_b: self
                            .pass_through_span(band_b, &other.net, None)
                            .unwrap_or(s.range),
                    })
                }
            } else if is_row_line
                && !point_a.is_some_and(|m| m.filtered)
                && !point_b.is_some_and(|m| m.filtered)
            {
                let ours = self.contacts_for_cell_pin_match(set);
                let theirs = self.contacts_for_cell_pin_match(other);
                let a_cands: Vec<CellPinCandidate<'_>> = ours
                    .iter()
                    .map(|p| CellPinCandidate {
                        name: p.name.as_str(),
                        window: window(p),
                        site_region: contact_region(p),
                        layer: contacts::layer_of(p),
                    })
                    .collect();
                let b_cands: Vec<CellPinCandidate<'_>> = theirs
                    .iter()
                    .map(|q| CellPinCandidate {
                        name: q.name.as_str(),
                        window: window(q),
                        site_region: contact_region(q),
                        layer: contacts::layer_of(q),
                    })
                    .collect();
                let found = match_cell_pins(&a_cands, &b_cands, mirror, centre_y, s.kind);
                let paired_a: BTreeSet<&str> = found.paired.iter().map(|(p, _)| *p).collect();
                let paired_b: BTreeSet<&str> = found.paired.iter().map(|(_, q)| *q).collect();
                let mut seen_unpaired_a: BTreeSet<&str> = BTreeSet::new();
                let mut seen_unpaired_b: BTreeSet<&str> = BTreeSet::new();
                let point_a_range = point_a.map(|m| m.range);
                let point_b_range = point_b.map(|m| m.range);
                let mut entry_unpaired = Vec::new();
                for (p, reason) in found.unpaired_a {
                    seen_unpaired_a.insert(p);
                    let contact = ours.iter().find(|c| c.name == p).copied();
                    let range = point_a_range
                        .or_else(|| self.pass_through_span(band_a, &set.net, contact))
                        .unwrap_or(s.range);
                    entry_unpaired.push((p.to_string(), set.net.clone(), range, reason));
                }
                for (q, reason) in found.unpaired_b {
                    seen_unpaired_b.insert(q);
                    let contact = theirs.iter().find(|c| c.name == q).copied();
                    let range = point_b_range
                        .or_else(|| self.pass_through_span(band_b, &other.net, contact))
                        .unwrap_or(s.range);
                    entry_unpaired.push((q.to_string(), other.net.clone(), range, reason));
                }
                if let (Some(x), Some(y)) = (point_a, point_b) {
                    for p in &x.nodes {
                        if !p.contact.is_empty()
                            && !paired_a.contains(p.contact.as_str())
                            && seen_unpaired_a.insert(p.contact.as_str())
                        {
                            entry_unpaired.push((p.contact.clone(), set.net.clone(), x.range, ""));
                        }
                    }
                    for q in &y.nodes {
                        if !q.contact.is_empty()
                            && !paired_b.contains(q.contact.as_str())
                            && seen_unpaired_b.insert(q.contact.as_str())
                        {
                            entry_unpaired.push((
                                q.contact.clone(),
                                other.net.clone(),
                                y.range,
                                "",
                            ));
                        }
                    }
                }
                Some(EntryCellMatch {
                    paired: found
                        .paired
                        .into_iter()
                        .map(|(p, q)| (p.to_string(), q.to_string()))
                        .collect(),
                    unpaired: entry_unpaired,
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: point_a_range.unwrap_or(s.range),
                    range_b: point_b_range.unwrap_or(s.range),
                })
            } else if let (Some(x), Some(y)) = (point_a, point_b) {
                let a_cands: Vec<CellPinCandidate<'_>> = x
                    .nodes
                    .iter()
                    .map(|p| CellPinCandidate {
                        name: p.contact.as_str(),
                        window: p.window.clone(),
                        site_region: p.site_region.clone(),
                        layer: p.layer.as_str(),
                    })
                    .collect();
                let b_cands: Vec<CellPinCandidate<'_>> = y
                    .nodes
                    .iter()
                    .map(|q| CellPinCandidate {
                        name: q.contact.as_str(),
                        window: q.window.clone(),
                        site_region: q.site_region.clone(),
                        layer: q.layer.as_str(),
                    })
                    .collect();
                if is_row_line && let Some(extra) = match_unrouted_exports() {
                    extra_export_matches.push(extra);
                }
                let found = match_cell_pins(&a_cands, &b_cands, mirror, centre_y, s.kind);
                let paired_a: BTreeSet<&str> = found.paired.iter().map(|(p, _)| *p).collect();
                let paired_b: BTreeSet<&str> = found.paired.iter().map(|(_, q)| *q).collect();
                let mut seen_unpaired_a: BTreeSet<&str> = BTreeSet::new();
                let mut seen_unpaired_b: BTreeSet<&str> = BTreeSet::new();
                let mut entry_unpaired = Vec::new();
                for (p, reason) in found.unpaired_a {
                    seen_unpaired_a.insert(p);
                    entry_unpaired.push((p.to_string(), set.net.clone(), x.range, reason));
                }
                for (q, reason) in found.unpaired_b {
                    seen_unpaired_b.insert(q);
                    entry_unpaired.push((q.to_string(), other.net.clone(), y.range, reason));
                }
                for p in &x.nodes {
                    if !p.contact.is_empty()
                        && !paired_a.contains(p.contact.as_str())
                        && seen_unpaired_a.insert(p.contact.as_str())
                    {
                        entry_unpaired.push((p.contact.clone(), set.net.clone(), x.range, ""));
                    }
                }
                for q in &y.nodes {
                    if !q.contact.is_empty()
                        && !paired_b.contains(q.contact.as_str())
                        && seen_unpaired_b.insert(q.contact.as_str())
                    {
                        entry_unpaired.push((q.contact.clone(), other.net.clone(), y.range, ""));
                    }
                }
                Some(EntryCellMatch {
                    paired: found
                        .paired
                        .into_iter()
                        .map(|(p, q)| (p.to_string(), q.to_string()))
                        .collect(),
                    unpaired: entry_unpaired,
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: x.range,
                    range_b: y.range,
                })
            } else if let (Some(x), None) = (point_a, point_b)
                && x.filtered
            {
                Some(EntryCellMatch {
                    paired: Vec::new(),
                    unpaired: x
                        .nodes
                        .iter()
                        .map(|p| (p.contact.clone(), set.net.clone(), x.range, ""))
                        .collect(),
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: x.range,
                    range_b: s.range,
                })
            } else if let (None, Some(y)) = (point_a, point_b)
                && y.filtered
            {
                Some(EntryCellMatch {
                    paired: Vec::new(),
                    unpaired: y
                        .nodes
                        .iter()
                        .map(|q| (q.contact.clone(), other.net.clone(), y.range, ""))
                        .collect(),
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: s.range,
                    range_b: y.range,
                })
            } else {
                None
            };
            entry_matches.push(entry);
        }
        // Statement-wide reconciliation: any pin assigned multiple distinct
        // partners across points of `s`, or left unpaired by any point of `s`,
        // cannot hold a valid partner anywhere in `s`.
        let mut partners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut globally_unpaired: BTreeSet<String> = BTreeSet::new();
        for entry in entry_matches
            .iter()
            .flatten()
            .chain(extra_export_matches.iter())
        {
            for (p, q) in &entry.paired {
                partners.entry(p.clone()).or_default().insert(q.clone());
                partners.entry(q.clone()).or_default().insert(p.clone());
            }
            for (c, ..) in &entry.unpaired {
                globally_unpaired.insert(c.clone());
            }
        }
        let conflicting_partners: BTreeSet<String> = partners
            .iter()
            .filter(|(_, set)| set.len() > 1)
            .map(|(k, _)| k.clone())
            .collect();
        let invalid_contacts: BTreeSet<String> = globally_unpaired
            .union(&conflicting_partners)
            .cloned()
            .collect();
        const CONFLICT_REASON: &str =
            "different joins pair this pin with conflicting mirror partners";
        for (idx, (a, b)) in s.judged.images.iter().enumerate() {
            match (&a.place, &b.place) {
                (Place::Set(set), Place::Set(other)) => {
                    let mirror = Mirror {
                        kind: s.kind,
                        centre: if s.kind.swaps_x() {
                            centre.or_else(|| self.axis(set).map(|axis| 4 * axis))
                        } else {
                            None
                        },
                        level: s.kind == SymmetryKind::MirrorX,
                    };
                    // Two sets of gate straps that it pairs, on a row's own
                    // line or on a track: each gate strap with the image
                    // set's at its mirror place as the rows place them, two
                    // heads that it pairs, whatever joins take them or
                    // their routing does.
                    if set.gate && other.gate {
                        let theirs = self.contacts_of(other);
                        for p in self.contacts_of(set) {
                            let p_reg = contact_region(p);
                            let image = theirs.iter().find(|q| {
                                let q_reg = contact_region(q);
                                images(
                                    &window(p),
                                    p_reg.as_ref(),
                                    contacts::layer_of(p),
                                    &window(q),
                                    q_reg.as_ref(),
                                    contacts::layer_of(q),
                                    mirror,
                                )
                            });
                            if let Some(q) = image {
                                let key = if p.name <= q.name {
                                    (p.name.clone(), q.name.clone())
                                } else {
                                    (q.name.clone(), p.name.clone())
                                };
                                if heads_seen.insert(key) {
                                    heads.push((p.name.clone(), q.name.clone()));
                                }
                            }
                        }
                    }
                    let mut resolved_cell_pairs: Option<BTreeMap<String, String>> = None;
                    let mut cell_pin_unpaired: BTreeSet<String> = BTreeSet::new();
                    if let Some(entry) = &entry_matches[idx] {
                        let mut map = BTreeMap::new();
                        for (c, net, range, reason) in &entry.unpaired {
                            cell_pin_unpaired.insert(c.clone());
                            unpaired.push((c.clone(), net.clone(), *range, *reason));
                        }
                        for (p, q) in &entry.paired {
                            if invalid_contacts.contains(p) || invalid_contacts.contains(q) {
                                let reason = if conflicting_partners.contains(p)
                                    || conflicting_partners.contains(q)
                                {
                                    CONFLICT_REASON
                                } else {
                                    ""
                                };
                                if cell_pin_unpaired.insert(p.clone()) {
                                    unpaired.push((
                                        p.clone(),
                                        entry.net_a.clone(),
                                        entry.range_a,
                                        reason,
                                    ));
                                }
                                if cell_pin_unpaired.insert(q.clone()) {
                                    unpaired.push((
                                        q.clone(),
                                        entry.net_b.clone(),
                                        entry.range_b,
                                        reason,
                                    ));
                                }
                            } else {
                                push_cell_pin(p, q);
                                map.insert(p.clone(), q.clone());
                            }
                        }
                        resolved_cell_pairs = Some(map);
                    }
                    let (x, y) = match (self.points.get(a), self.points.get(b)) {
                        (Some(x), Some(y)) => (x, y),
                        // A filtered whole-row strap on a mirrored row may
                        // select pins from one half alone, leaving the
                        // image half's point absent; list those pins as
                        // unpaired rather than silently dropping them.
                        (Some(x), None) if x.filtered => {
                            for p in &x.nodes {
                                if !cell_pin_unpaired.contains(p.contact.as_str()) {
                                    unpaired.push((
                                        p.contact.clone(),
                                        set.net.clone(),
                                        x.range,
                                        "",
                                    ));
                                }
                            }
                            continue;
                        }
                        (None, Some(y)) if y.filtered => {
                            for q in &y.nodes {
                                if !cell_pin_unpaired.contains(q.contact.as_str()) {
                                    unpaired.push((
                                        q.contact.clone(),
                                        other.net.clone(),
                                        y.range,
                                        "",
                                    ));
                                }
                            }
                            continue;
                        }
                        _ => continue,
                    };
                    let list_unpaired = |set: &Set| {
                        x.filtered
                            || y.filtered
                            || matches!(
                                self.variant.thing(self.lines.band(set.of.band)).def,
                                Def::Cells(_) | Def::CapacitorUnits(_)
                            )
                    };
                    let mut any = false;
                    // The first contact that makes a node and has no
                    // contact of the image set at its mirror place, the
                    // placement's evidence; one whose image stands there
                    // but makes no node, on its own metal, is none.
                    let mut lost: Option<&Landed> = None;
                    for p in &x.nodes {
                        let image = if let Some(cell_map) = &resolved_cell_pairs
                            && !p.contact.is_empty()
                        {
                            cell_map
                                .get(p.contact.as_str())
                                .and_then(|target| y.nodes.iter().find(|q| q.contact == *target))
                        } else {
                            y.nodes.iter().find(|q| {
                                images(
                                    &p.window,
                                    p.site_region.as_ref(),
                                    &p.layer,
                                    &q.window,
                                    q.site_region.as_ref(),
                                    &q.layer,
                                    mirror,
                                )
                            })
                        };
                        if p.node.is_some() && image.is_none() && lost.is_none() {
                            lost = Some(p);
                        }
                        // A pair's join and its image, which make the two
                        // pairs' constructions each other's images, or of a
                        // pair whose image is a join of none, its fallback
                        // (opposing.rs).
                        if let Some(q) = image
                            && (p.site.is_some() || q.site.is_some())
                        {
                            let point = |l: &Landed| Mapped {
                                site: l.site.clone(),
                                node: l.node.clone(),
                            };
                            let link = (point(p), point(q));
                            if !links.contains(&link) {
                                links.push(link);
                            }
                        }
                        match (&p.node, image) {
                            (Some(n), Some(Landed { node: Some(m), .. })) => {
                                any = true;
                                push(n.clone(), m.clone());
                            }
                            (_, None)
                                if list_unpaired(set)
                                    && !cell_pin_unpaired.contains(p.contact.as_str()) =>
                            {
                                unpaired.push((p.contact.clone(), set.net.clone(), x.range, ""));
                            }
                            _ => {}
                        }
                    }
                    // Two sets of nodes that pair none, the first such
                    // where the placement is why: its first contact that
                    // makes a node with no image as placed, and the image
                    // set's contacts.
                    if !any
                        && missed.is_none()
                        && let Some(p) = lost
                    {
                        missed = Some(Missed {
                            contact: p.clone(),
                            image: image_window(&p.window, mirror),
                            net: other.net.clone(),
                            others: y.nodes.clone(),
                        });
                    }
                    // A pin of the image set that has none in the first is
                    // listed as well, as the front end lists each two sets
                    // once.
                    if list_unpaired(other) {
                        for q in &y.nodes {
                            if cell_pin_unpaired.contains(q.contact.as_str()) {
                                continue;
                            }
                            let image = if let Some(cell_map) = &resolved_cell_pairs
                                && !q.contact.is_empty()
                            {
                                cell_map.iter().any(|(src, dst)| {
                                    dst == &q.contact && x.nodes.iter().any(|p| p.contact == *src)
                                })
                            } else {
                                x.nodes.iter().any(|p| {
                                    images(
                                        &q.window,
                                        q.site_region.as_ref(),
                                        &q.layer,
                                        &p.window,
                                        p.site_region.as_ref(),
                                        &p.layer,
                                        mirror,
                                    )
                                })
                            };
                            if !image {
                                unpaired.push((q.contact.clone(), other.net.clone(), y.range, ""));
                            }
                        }
                    }
                }
                // A free end that is its own image holds nothing.
                (Place::End(..), _) if a == b => {}
                _ => {
                    if let (Some(p), Some(q)) = (self.node_at(s, a), self.node_at(s, b)) {
                        push(p, q);
                    }
                }
            }
        }
        for entry in &extra_export_matches {
            let mut seen_extra_unpaired: BTreeSet<String> = BTreeSet::new();
            for (c, net, range, reason) in &entry.unpaired {
                seen_extra_unpaired.insert(c.clone());
                unpaired.push((c.clone(), net.clone(), *range, *reason));
            }
            for (p, q) in &entry.paired {
                if invalid_contacts.contains(p) || invalid_contacts.contains(q) {
                    let reason =
                        if conflicting_partners.contains(p) || conflicting_partners.contains(q) {
                            CONFLICT_REASON
                        } else {
                            ""
                        };
                    if seen_extra_unpaired.insert(p.clone()) {
                        unpaired.push((p.clone(), entry.net_a.clone(), entry.range_a, reason));
                    }
                    if seen_extra_unpaired.insert(q.clone()) {
                        unpaired.push((q.clone(), entry.net_b.clone(), entry.range_b, reason));
                    }
                } else {
                    push_cell_pin(p, q);
                }
            }
        }
        for (contact, net, range, reason) in unpaired {
            self.list_unpaired(&contact, &net, (name, s.range), range, reason);
        }
        Paired {
            pairs,
            heads,
            cell_pins,
            links,
            missed,
        }
    }

    /// Whether a legacy `pass_through` statement explicitly passes `net` on
    /// `band` (distinct from authored `interface` child-site exports).
    fn has_pass_through_statement(&self, band: Id, net: &str) -> bool {
        self.variant.statements.iter().any(|st| {
            matches!(
                &st.kind,
                StatementKind::PassThrough { rows, ports }
                    if rows.contains(&band) && ports.iter().any(|p| p == net)
            )
        })
    }

    /// The text range of the `pass_through` statement or authored interface
    /// child-site export passing `net` on `band` (and `contact` when given),
    /// read directly from `self.variant` so it is available before authored
    /// interface expansion.
    fn pass_through_span(&self, band: Id, net: &str, contact: Option<&Contact>) -> Option<Span> {
        if let Some(range) = self
            .variant
            .statements
            .iter()
            .find_map(|st| match &st.kind {
                StatementKind::PassThrough { rows, ports }
                    if rows.contains(&band) && ports.iter().any(|p| p == net) =>
                {
                    Some(st.range)
                }
                _ => None,
            })
        {
            return Some(range);
        }
        let iface = self.variant.interface.as_ref()?;
        let match_expr = |expr: &AccessExpr| -> Option<Span> {
            fn walk(
                this: &Expander<'_>,
                band: Id,
                net: &str,
                contact: Option<&Contact>,
                expr: &AccessExpr,
            ) -> Option<Span> {
                match expr {
                    AccessExpr::Site { pin, range } => match contact {
                        Some(c) => {
                            let key_ok = pin.site.as_ref().is_none_or(|k| k.value == c.site_key);
                            (pin.device == c.device && pin.terminal == c.terminal && key_ok)
                                .then_some(*range)
                        }
                        None => {
                            let Def::Cells(cells) = &this.variant.thing(band).def else {
                                return None;
                            };
                            let in_band = cells.pattern.left.iter().any(|d| d == &pin.device)
                                || cells
                                    .pattern
                                    .right
                                    .as_ref()
                                    .is_some_and(|r| r.iter().any(|d| d == &pin.device));
                            in_band.then_some(*range)
                        }
                    },
                    AccessExpr::ContactSet(cs) => {
                        if this.lines.band(cs.of.band) != band || cs.net != net {
                            return None;
                        }
                        if let Some(c) = contact {
                            let selected = this.resolve_contact_set_readonly(cs);
                            if !selected.iter().any(|m| m.name == c.name) {
                                return None;
                            }
                        }
                        Some(cs.range)
                    }
                    AccessExpr::Union { items, .. } => items
                        .iter()
                        .find_map(|item| walk(this, band, net, contact, item)),
                    _ => None,
                }
            }
            walk(self, band, net, contact, expr)
        };
        for port in &iface.ports {
            if port.name != net {
                continue;
            }
            match &port.body {
                PortBody::Single(expr) => {
                    if let Some(range) = match_expr(expr) {
                        return Some(range);
                    }
                }
                PortBody::Sites { sites, .. } => {
                    for site in sites {
                        if let Some(range) = match_expr(&site.access) {
                            return Some(range);
                        }
                    }
                }
                PortBody::Forward {
                    instance,
                    child_port,
                    ..
                } => {
                    let Def::Cells(cells) = &self.variant.thing(band).def else {
                        continue;
                    };
                    let direct = cells.pattern.left.iter().any(|d| d == instance)
                        || cells
                            .pattern
                            .right
                            .as_ref()
                            .is_some_and(|r| r.iter().any(|d| d == instance));
                    if direct {
                        let matches = match contact {
                            Some(c) => c.device == *instance && c.terminal == *child_port,
                            None => true,
                        };
                        if matches {
                            return Some(port.range);
                        }
                    } else if let Some(sub) = &cells.subcell
                        && self
                            .variant
                            .callees
                            .iter()
                            .any(|p| p.name == *sub && p.instances.iter().any(|x| x == instance))
                    {
                        let matches = match contact {
                            Some(c) => c.device == *sub && c.terminal == net,
                            None => true,
                        };
                        if matches {
                            return Some(port.range);
                        }
                    }
                }
            }
        }
        None
    }

    /// Contacts on `band` (restricted to `half` when given) explicitly exported
    /// for `net` by `self.variant.interface` (`site(...)` or `contact_set(...)`,
    /// including optional sites).
    fn authored_exported_contacts(&self, band: Id, net: &str, half: Option<Half>) -> Vec<&Contact> {
        let Some(iface) = self.variant.interface.as_ref() else {
            return Vec::new();
        };
        let label = self.variant.thing(band).label.clone().unwrap_or_default();
        let Some(row) = self.placed.row(&label) else {
            return Vec::new();
        };
        struct WalkCtx<'a, 'b> {
            this: &'b Expander<'a>,
            row: &'a placed_rust_proto::ledare::rows::Row,
            band: Id,
            net: &'b str,
            half: Option<Half>,
        }
        impl<'a> WalkCtx<'a, '_> {
            fn in_half(&self, device: &str) -> bool {
                let Some(h) = self.half else {
                    return true;
                };
                let Def::Cells(cells) = &self.this.variant.thing(self.band).def else {
                    return true;
                };
                device.is_empty()
                    || cells.pattern.left.is_empty()
                    || cells
                        .pattern
                        .half(Some(h))
                        .iter()
                        .any(|d| d.as_str() == device)
            }

            fn walk(
                &self,
                expr: &AccessExpr,
                seen: &mut BTreeSet<&'a str>,
                out: &mut Vec<&'a Contact>,
            ) {
                match expr {
                    AccessExpr::Site { pin, .. } => {
                        if !self.in_half(&pin.device) {
                            return;
                        }
                        if let Ok(c) = self.this.placed.select_child_site(
                            self.row,
                            &pin.device,
                            &pin.terminal,
                            pin.site.as_ref().map(|s| s.value.as_str()),
                            "symmetry",
                        ) && seen.insert(c.name.as_str())
                        {
                            out.push(c);
                        }
                    }
                    AccessExpr::ContactSet(cs) => {
                        if self.this.lines.band(cs.of.band) != self.band || cs.net != self.net {
                            return;
                        }
                        for c in self.this.resolve_contact_set_readonly(cs) {
                            if self.in_half(&c.device) && seen.insert(c.name.as_str()) {
                                out.push(c);
                            }
                        }
                    }
                    AccessExpr::Union { items, .. } => {
                        for item in items {
                            self.walk(item, seen, out);
                        }
                    }
                    _ => {}
                }
            }
        }
        let ctx = WalkCtx {
            this: self,
            row,
            band,
            net,
            half,
        };
        let mut out: Vec<&Contact> = Vec::new();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for port in &iface.ports {
            if port.name != net {
                continue;
            }
            match &port.body {
                PortBody::Single(expr) => {
                    ctx.walk(expr, &mut seen, &mut out);
                }
                PortBody::Sites { sites, .. } => {
                    for site in sites {
                        ctx.walk(&site.access, &mut seen, &mut out);
                    }
                }
                PortBody::Forward {
                    instance,
                    child_port,
                    ..
                } => {
                    let Def::Cells(cells) = &self.variant.thing(band).def else {
                        continue;
                    };
                    let target =
                        if cells.pattern.left.iter().any(|d| d == instance)
                            || cells
                                .pattern
                                .right
                                .as_ref()
                                .is_some_and(|r| r.iter().any(|d| d == instance))
                        {
                            Some((instance.as_str(), child_port.as_str()))
                        } else if let Some(sub) = &cells.subcell
                            && self.variant.callees.iter().any(|p| {
                                p.name == *sub && p.instances.iter().any(|x| x == instance)
                            })
                        {
                            Some((sub.as_str(), net))
                        } else {
                            None
                        };
                    if let Some((dev, term)) = target
                        && ctx.in_half(dev)
                    {
                        for c in &row.contacts {
                            if c.device == dev && c.terminal == term && seen.insert(c.name.as_str())
                            {
                                out.push(c);
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Contacts participating in cell-pin symmetry matching for `set`: all
    /// default contacts of `set` plus any optional sites explicitly exported by
    /// `self.variant.interface` on `set`'s band, half, and net.
    fn contacts_for_cell_pin_match(&self, set: &Set) -> Vec<&Contact> {
        let mut out = self.contacts_of(set);
        let band = self.lines.band(set.of.band);
        let mut seen: BTreeSet<&str> = out.iter().map(|c| c.name.as_str()).collect();
        for c in self.authored_exported_contacts(band, &set.net, set.of.half) {
            if c.optional_site && seen.insert(c.name.as_str()) {
                out.push(c);
            }
        }
        out
    }

    /// Four times the statement's vertical reflection centre
    /// (`y0 + y1 + y0' + y1'`), when a written `about` names two contacts on
    /// the exact same two bands `{band_a, band_b}` as the paired cell-pin sets
    /// (so each pin stack and its row's `about` contact sit rigidly in the same
    /// row, invariant under lowering's gap widening). Returns `None` otherwise.
    fn written_centre_y(&self, s: &Symmetry, band_a: Id, band_b: Id) -> Option<i64> {
        let centre = s.judged.centres.first()?;
        let (ca, cb) = self.written_about(s)?;
        let ca_band = self.lines.band(centre.a.of.band);
        let cb_band = self.lines.band(centre.b.of.band);
        if (ca_band == band_a && cb_band == band_b) || (ca_band == band_b && cb_band == band_a) {
            let wa = window(ca);
            let wb = window(cb);
            Some(wa.y0 + wa.y1 + wb.y0 + wb.y1)
        } else {
            None
        }
    }

    /// Lists `contact`, a row of cells' pin of `net` that `statement`, the
    /// statement's correspondence's name and its place, gives no image,
    /// taken at `range`, once for each statement (`Expanded.unpaired`).
    fn list_unpaired(
        &mut self,
        contact: &str,
        net: &str,
        statement: (&str, Span),
        range: Span,
        reason: &str,
    ) {
        let (name, at) = statement;
        if self
            .unpaired
            .iter()
            .any(|u| u.contact == contact && u.statement == name)
        {
            return;
        }
        self.unpaired.push(UnpairedPin {
            contact: contact.to_string(),
            statement: name.to_string(),
            start: range.start,
            end: range.end,
            pin: pin_words(contact, net),
            statement_start: at.start,
            reason: reason.to_string(),
            ..Default::default()
        });
    }

    /// Lists each pin that a `pass_through` passes (`passed`) that a
    /// symmetry statement compares, its row among the statement's lines,
    /// and gives no other pin as image: no pin of the partner net at its
    /// mirror place on its layer, in the row that the statement takes its
    /// row to, as the rows place them, but the pin itself where it stands
    /// on the axis. A pin passed through is the cell's pin, whose place the
    /// symmetry test reads, and a lone one is listed wherever it stands
    /// (proposals/done/stick_hierarchy.md, "Symmetry over cells": the DAC
    /// comparator's one `clk` pin is listed, not refused). Each is taken at
    /// the `pass_through` whose rows hold it.
    pub(super) fn unpaired_passed(&mut self, rows: &Rows, passed: &[PassedPin]) {
        let variant = self.variant;
        let several = variant.frames.len() > 1;
        // Each passed or authored-interface child-site pin's contact and band,
        // and the statement/export span that exposes it.
        let mut found: Vec<(&Contact, Id, Span)> = Vec::new();
        let mut seen: BTreeSet<(&str, Id)> = BTreeSet::new();
        for st in &variant.statements {
            let StatementKind::PassThrough {
                rows: passing,
                ports,
            } = &st.kind
            else {
                continue;
            };
            for pin in passed.iter().filter(|pin| ports.contains(&pin.port)) {
                for name in &pin.contacts {
                    let placed = rows.rows.iter().find_map(|row| {
                        let contact = row.contacts.iter().find(|c| c.name == *name)?;
                        let band = variant.things.iter().position(|t| {
                            matches!(t.def, Def::Cells(_))
                                && t.label.as_deref() == Some(row.name.as_str())
                        })?;
                        Some((contact, Id(band as u32)))
                    });
                    if let Some((contact, band)) = placed
                        && passing.contains(&band)
                        && seen.insert((contact.name.as_str(), band))
                    {
                        found.push((contact, band, st.range));
                    }
                }
            }
        }
        if let Some(authored) = self.authored_interface.as_ref() {
            for port in &authored.ports {
                for site in &port.sites {
                    for leaf in &site.leaves {
                        let Some(
                            expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::ChildSite(
                                cs,
                            ),
                        ) = &leaf.kind
                        else {
                            continue;
                        };
                        let placed = rows.rows.iter().find_map(|row| {
                            if row.name != cs.row {
                                return None;
                            }
                            let contact = row.contacts.iter().find(|c| c.name == cs.contact)?;
                            let band = variant.things.iter().position(|t| {
                                matches!(t.def, Def::Cells(_))
                                    && t.label.as_deref() == Some(row.name.as_str())
                            })?;
                            Some((contact, Id(band as u32)))
                        });
                        if let Some((contact, band)) = placed
                            && seen.insert((contact.name.as_str(), band))
                        {
                            found.push((
                                contact,
                                band,
                                Span {
                                    start: leaf.start,
                                    end: leaf.end,
                                },
                            ));
                        }
                    }
                }
            }
        }
        // Optional sites participate in symmetry pairing only when actively
        // exported or joined by the layout.
        let mut active_optional: BTreeSet<String> = found
            .iter()
            .filter(|(c, ..)| c.optional_site)
            .map(|(c, ..)| c.name.clone())
            .collect();
        for made in self.points.values() {
            for landed in &made.nodes {
                if !landed.contact.is_empty() {
                    active_optional.insert(landed.contact.clone());
                }
            }
        }
        for &frame in &variant.frames {
            for s in &variant.frame(frame).symmetry {
                let name = if several {
                    format!("{}.{}", self.frame_name(frame), s.text)
                } else {
                    s.text.clone()
                };
                let written = self
                    .written_about(s)
                    .map(|(p, q)| window(p).x0 + window(p).x1 + window(q).x0 + window(q).x1);
                for &(contact, band, range) in &found {
                    // The row that the statement takes the pin's row to,
                    // where it compares it.
                    let Some(&(a, b)) = s
                        .judged
                        .lines
                        .iter()
                        .find(|(a, b)| *a == band || *b == band)
                    else {
                        continue;
                    };
                    let image = if a == band { b } else { a };
                    let label = |id: Id| variant.thing(id).label.clone().unwrap_or_default();
                    let (Some(own), Some(row)) = (
                        self.placed.row(&label(band)),
                        self.placed.row(&label(image)),
                    ) else {
                        continue;
                    };
                    let mirror = Mirror {
                        kind: s.kind,
                        centre: if s.kind.swaps_x() {
                            written.or(Some(4 * self.placed.axis(own)))
                        } else {
                            None
                        },
                        level: s.kind == SymmetryKind::MirrorX,
                    };
                    let partner = s.partner(contacts::net_of(contact));
                    let contact_reg = contact_region(contact);
                    let imaged = row.contacts.iter().any(|c| {
                        let c_reg = contact_region(c);
                        c.name != contact.name
                            && (!c.optional_site || active_optional.contains(&c.name))
                            && contacts::net_of(c) == partner
                            && images(
                                &window(contact),
                                contact_reg.as_ref(),
                                contacts::layer_of(contact),
                                &window(c),
                                c_reg.as_ref(),
                                contacts::layer_of(c),
                                mirror,
                            )
                    });
                    if !imaged {
                        let net = contacts::net_of(contact);
                        self.list_unpaired(&contact.name, net, (&name, s.range), range, "");
                    }
                }
            }
        }
    }

    /// Refuses each statement that pairs no node and would hold nothing
    /// ([`idle`]), unless it lists a row of cells' pin without an image,
    /// from its sets or from `pass_through` ([`Self::unpaired_passed`]),
    /// which shows it: so this runs once both have listed theirs.
    pub(super) fn refuse_idle(&mut self) {
        for (name, range, said) in std::mem::take(&mut self.idle) {
            if !self.unpaired.iter().any(|u| u.statement == name) {
                self.fail(range, said);
            }
        }
    }

    /// `s`'s centre: two contacts that are each other's images. A written
    /// `about` binds: where its sets' first contacts can't give it, it is
    /// refused at its place, and no other is searched.
    fn about(&mut self, s: &Symmetry, statement: &str) -> Option<(String, String)> {
        if let Some((x, y)) = &s.about {
            let centre = s.judged.centres.first()?;
            let found: Vec<Option<String>> = [(&centre.a, x), (&centre.b, y)]
                .into_iter()
                .map(|(set, written)| self.written_centre(set, written))
                .collect();
            let [Some(a), Some(b)] = &found[..] else {
                return None;
            };
            return Some((a.clone(), b.clone()));
        }
        let unpaired_here: BTreeSet<&str> = self
            .unpaired
            .iter()
            .filter(|u| u.statement == statement)
            .map(|u| u.contact.as_str())
            .collect();
        let paired_here: Vec<(&str, &str)> = self
            .cell_pin_pairs
            .iter()
            .filter(|p| p.name == statement)
            .flat_map(|p| {
                p.pins
                    .iter()
                    .map(|pair| (pair.first.as_str(), pair.second.as_str()))
            })
            .filter(|(p, q)| !unpaired_here.contains(p) && !unpaired_here.contains(q))
            .collect();
        for candidate in &s.judged.centres {
            let (a, b) = (
                self.centre_contacts_of(&candidate.a),
                self.centre_contacts_of(&candidate.b),
            );
            let mirror = Mirror {
                kind: s.kind,
                centre: if s.kind.swaps_x() {
                    self.axis(&candidate.a).map(|axis| 4 * axis)
                } else {
                    None
                },
                level: s.kind == SymmetryKind::MirrorX,
            };
            let band_a = self.lines.band(candidate.a.of.band);
            let band_b = self.lines.band(candidate.b.of.band);
            let both_cells = matches!(self.variant.thing(band_a).def, Def::Cells(_))
                && matches!(self.variant.thing(band_b).def, Def::Cells(_));
            // For rows of cells, prefer resolved one-to-one `cell_pin_pairs`
            // from `pairs()` (excluding any contact marked unpaired) and fall
            // back to `match_cell_pins` over live, non-unpaired pins so
            // automatic centre discovery never picks an unpaired stacked site
            // over a uniquely paired partner.
            let found = if both_cells {
                let a_names: BTreeSet<&str> = a
                    .iter()
                    .filter(|c| {
                        self.pin_nodes.contains_key(&c.name)
                            && !unpaired_here.contains(c.name.as_str())
                    })
                    .map(|c| c.name.as_str())
                    .collect();
                let b_names: BTreeSet<&str> = b
                    .iter()
                    .filter(|d| {
                        self.pin_nodes.contains_key(&d.name)
                            && !unpaired_here.contains(d.name.as_str())
                    })
                    .map(|d| d.name.as_str())
                    .collect();
                let from_resolved = paired_here.iter().find_map(|&(p, q)| {
                    let (first, second) = if a_names.contains(p) && b_names.contains(q) {
                        (p, q)
                    } else if a_names.contains(q) && b_names.contains(p) {
                        (q, p)
                    } else {
                        return None;
                    };
                    Some((
                        self.pin_nodes.get(first)?.clone(),
                        self.pin_nodes.get(second)?.clone(),
                    ))
                });
                from_resolved.or_else(|| {
                    let a_cands: Vec<CellPinCandidate<'_>> = a
                        .iter()
                        .filter(|c| a_names.contains(c.name.as_str()))
                        .map(|c| CellPinCandidate {
                            name: c.name.as_str(),
                            window: window(c),
                            site_region: contact_region(c),
                            layer: contacts::layer_of(c),
                        })
                        .collect();
                    let b_cands: Vec<CellPinCandidate<'_>> = b
                        .iter()
                        .filter(|d| b_names.contains(d.name.as_str()))
                        .map(|d| CellPinCandidate {
                            name: d.name.as_str(),
                            window: window(d),
                            site_region: contact_region(d),
                            layer: contacts::layer_of(d),
                        })
                        .collect();
                    let matched = match_cell_pins(&a_cands, &b_cands, mirror, None, s.kind);
                    matched.paired.into_iter().find_map(|(p, q)| {
                        Some((
                            self.pin_nodes.get(p)?.clone(),
                            self.pin_nodes.get(q)?.clone(),
                        ))
                    })
                })
            } else {
                // The first contact of the one that has an image in the other,
                // both pins of the graph, from which the lowering finds the
                // centre, each of the one's contacts tried in turn.
                a.iter().find_map(|c| {
                    let a_node = self.pin_nodes.get(&c.name)?;
                    let c_reg = contact_region(c);
                    b.iter().find_map(|d| {
                        let b_node = self.pin_nodes.get(&d.name)?;
                        let d_reg = contact_region(d);
                        images(
                            &window(c),
                            c_reg.as_ref(),
                            contacts::layer_of(c),
                            &window(d),
                            d_reg.as_ref(),
                            contacts::layer_of(d),
                            mirror,
                        )
                        .then(|| (a_node.clone(), b_node.clone()))
                    })
                })
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    /// For a track-only `mirror_y(..., about = track)` whose axis height is
    /// free (`s.judged.free`), ties the free centre `$centre.<name>.y` to
    /// `track`'s drawn height when `pairs` holds no matched point on `track`:
    /// groups `track`'s drawn wire nodes by actual y-equality in the graph
    /// (horizontal segments, `Via.at`/`Via.on`, pins on one rail source,
    /// zero-distance y constraints from `most_gap(..., ..., 0)`, and `mirror_x`
    /// pairs); if all drawn wire nodes share one height, pairs one of them with
    /// itself so the lowering holds `$centre.y == track.y`; otherwise refuses
    /// at `s.range` with why `track` has no single height.
    fn anchor_about_track(
        &mut self,
        s: &Symmetry,
        track: Id,
        pairs: &mut Vec<(String, String)>,
        mirror_x_pairs: &[(String, String)],
    ) -> bool {
        let Def::Track(t) = &self.variant.thing(track).def else {
            return true;
        };
        let is_boundary = |name: &str| {
            self.graph
                .nodes
                .iter()
                .any(|n| matches!(&n.kind, Some(node::Kind::Boundary(b)) if b.name == name))
        };
        let mut wire_nodes: Vec<String> = Vec::new();
        let mut wire_seen: BTreeSet<String> = BTreeSet::new();
        let mut all_nodes: BTreeSet<String> = BTreeSet::new();
        let mut push_wire_node = |n: &str| {
            if self.has_node(n) {
                all_nodes.insert(n.to_string());
                if wire_seen.insert(n.to_string()) {
                    wire_nodes.push(n.to_string());
                }
            }
        };
        for &w in &t.wires {
            let Some(made) = self.wires_made.get(&w) else {
                continue;
            };
            if !made.pieces.is_empty() {
                for (_, left, right) in &made.pieces {
                    push_wire_node(left);
                    push_wire_node(right);
                }
            } else {
                for n in &made.metal {
                    push_wire_node(n);
                }
            }
        }
        // Stations landed on `track` (including bracketed column landings) also
        // lie at `track`'s height.
        for (&(_, line), station) in &self.stations {
            if line == track && self.made.contains(&station.name) {
                all_nodes.insert(station.name.clone());
            }
        }
        if pairs
            .iter()
            .any(|(u, v)| all_nodes.contains(u) && all_nodes.contains(v))
        {
            return true;
        }
        if wire_nodes.is_empty() {
            self.fail(
                s.range,
                format!(
                    "this mirror_y names {} as its `about`, which draws no wire to place the axis \
                     height on: draw a wire on {}, or leave `about` out",
                    self.variant.name(track),
                    self.variant.name(track),
                ),
            );
            return false;
        }
        // Group all single-y items in the emitted graph by guaranteed
        // y-equality: horizontal LEFT/RIGHT segments, Via.at / Via.on,
        // same-source pins on `track` or continued horizontal rails,
        // zero-distance y constraints (`most_gap(..., ..., 0)`), and `mirror_x`
        // pairs.
        let mut single_y: BTreeSet<String> = all_nodes.clone();
        let mut pin_source: BTreeMap<String, String> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) => {
                    single_y.insert(v.name.clone());
                }
                Some(node::Kind::Junction(j)) => {
                    single_y.insert(j.name.clone());
                }
                Some(node::Kind::Pin(p)) => {
                    single_y.insert(p.name.clone());
                    pin_source.insert(p.name.clone(), p.source.clone());
                }
                Some(node::Kind::Boundary(b))
                    if matches!(
                        b.side.as_known(),
                        Some(BoundarySide::LEFT | BoundarySide::RIGHT)
                    ) =>
                {
                    single_y.insert(b.name.clone());
                }
                _ => {}
            }
        }
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::LEFT | SegmentDir::RIGHT)
            ) {
                single_y.insert(seg.name.clone());
            }
        }
        // An `ON_TRACK` or `FEET_ON_TRACK` pair's via slots land on its horizontal run
        // via `Via.on`, so `mirror_x` pairs naming them hold the two runs at
        // one height even before `constructions()` builds the sites/fallbacks.
        for o in &self.opposing {
            if super::opposing::lands_on_track(o.family) && o.track.is_some() {
                single_y.insert(constructions::slot_name(&o.site, "upper_via"));
                single_y.insert(constructions::slot_name(&o.site, "lower_via"));
            }
        }
        // A stepped via stack's upper via lands on its run likewise.
        for s in &self.stepped {
            single_y.insert(constructions::slot_name(&s.site, "high_via"));
        }
        let mut parent: BTreeMap<String, String> =
            single_y.iter().map(|n| (n.clone(), n.clone())).collect();
        let find = |parent: &mut BTreeMap<String, String>, start: &str| -> String {
            let mut cur = start.to_string();
            let mut trail = Vec::new();
            while let Some(p) = parent.get(&cur) {
                if *p == cur {
                    break;
                }
                trail.push(cur.clone());
                cur = p.clone();
            }
            for node in trail {
                parent.insert(node, cur.clone());
            }
            cur
        };
        let unite = |parent: &mut BTreeMap<String, String>, a: &str, b: &str| {
            let (ra, rb) = (find(parent, a), find(parent, b));
            if ra != rb {
                let (root, merged) = if ra <= rb { (ra, rb) } else { (rb, ra) };
                parent.insert(merged, root);
            }
        };
        let pin_continues: BTreeSet<String> = self
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Pin(p)) if p.continues => Some(p.name.clone()),
                _ => None,
            })
            .collect();
        let mut horiz_rail_pins: BTreeMap<String, String> = BTreeMap::new();
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::LEFT | SegmentDir::RIGHT)
            ) {
                if single_y.contains(&seg.start) {
                    unite(&mut parent, &seg.name, &seg.start);
                }
                if single_y.contains(&seg.end) {
                    unite(&mut parent, &seg.name, &seg.end);
                }
                for endpoint in [&seg.start, &seg.end] {
                    let is_cont = (seg.continues && endpoint == &seg.start)
                        || pin_continues.contains(endpoint);
                    if is_cont
                        && single_y.contains(endpoint)
                        && let Some(source) = pin_source.get(endpoint)
                    {
                        match horiz_rail_pins.entry(source.clone()) {
                            std::collections::btree_map::Entry::Occupied(e) => {
                                unite(&mut parent, e.get(), endpoint);
                            }
                            std::collections::btree_map::Entry::Vacant(e) => {
                                e.insert(endpoint.clone());
                            }
                        }
                    }
                }
            }
        }
        let mut track_pins_by_source: BTreeMap<&str, String> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) if single_y.contains(&v.name) => {
                    if let Some(at) = &v.at
                        && single_y.contains(at)
                    {
                        unite(&mut parent, &v.name, at);
                    }
                    if let Some(span) = v.on.as_option() {
                        if single_y.contains(&span.first) {
                            unite(&mut parent, &v.name, &span.first);
                        }
                        if single_y.contains(&span.second) {
                            unite(&mut parent, &v.name, &span.second);
                        }
                    }
                }
                Some(node::Kind::Pin(p)) if all_nodes.contains(&p.name) => {
                    match track_pins_by_source.entry(p.source.as_str()) {
                        std::collections::btree_map::Entry::Occupied(e) => {
                            unite(&mut parent, e.get(), &p.name);
                        }
                        std::collections::btree_map::Entry::Vacant(e) => {
                            e.insert(p.name.clone());
                        }
                    }
                }
                _ => {}
            }
        }
        for o in &self.opposing {
            if super::opposing::lands_on_track(o.family)
                && let Some((left, right)) = &o.track
            {
                for slot in [
                    constructions::slot_name(&o.site, "upper_via"),
                    constructions::slot_name(&o.site, "lower_via"),
                ] {
                    if single_y.contains(left) {
                        unite(&mut parent, &slot, left);
                    }
                    if single_y.contains(right) {
                        unite(&mut parent, &slot, right);
                    }
                }
            }
        }
        for s in &self.stepped {
            let slot = constructions::slot_name(&s.site, "high_via");
            for end in [&s.track.0, &s.track.1] {
                if single_y.contains(end) {
                    unite(&mut parent, &slot, end);
                }
            }
        }
        for d in &self.graph.distances {
            if d.across_y
                && d.most == 0
                && single_y.contains(&d.first)
                && single_y.contains(&d.second)
            {
                unite(&mut parent, &d.first, &d.second);
            }
        }
        for (a, b) in mirror_x_pairs {
            if single_y.contains(a) && single_y.contains(b) {
                unite(&mut parent, a, b);
            }
        }
        let mut components: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for n in &wire_nodes {
            let root = find(&mut parent, n);
            components.entry(root).or_default().push(n.clone());
        }
        if components.len() == 1 {
            let nodes = components.into_values().next().expect("single component");
            let anchor = nodes
                .iter()
                .find(|n| !is_boundary(n))
                .or_else(|| nodes.first())
                .expect("non-empty component")
                .clone();
            pairs.push((anchor.clone(), anchor));
            return true;
        }
        self.fail(
            s.range,
            format!(
                "this mirror_y names {} as its `about`, which has {} separate horizontal runs \
                 that Stick does not hold at one height, so its drawn height is ambiguous: give \
                 `about` a track whose drawn wire holds one height, or pair points on it",
                self.variant.name(track),
                components.len(),
            ),
        );
        false
    }

    /// For a `mirror_y` whose axis height is free (`s.judged.free`) in a
    /// frame whose rows have no `|` to give a mirrored contact pair, any
    /// taken native pin of `frame` paired with itself: `graph_rows.rs` checks
    /// that `Correspondence.about` names two native pins even though
    /// `Transform::MIRROR_Y` with `free = [Y]` reads `about` for neither axis.
    fn free_mirror_y_about(&self, frame: Id) -> Option<(String, String)> {
        let variant = self.variant;
        let frame_rows = || {
            variant
                .frame(frame)
                .rows
                .iter()
                .filter(|&&line| !matches!(variant.thing(line).def, Def::Track(_)))
                .filter_map(|&line| variant.thing(self.lines.band(line)).label.as_deref())
                .filter_map(|name| self.placed.row(name))
        };
        for row in frame_rows() {
            for contact in &row.contacts {
                if let Some(node) = self.pin_nodes.get(&contact.name) {
                    return Some((node.clone(), node.clone()));
                }
            }
        }
        // Continued horizontal rails emit `Pin` nodes via `rail_pin` without
        // recording them in `pin_nodes`; any such `Pin` belonging to a row of
        // `frame` is also a valid native pin for `Correspondence.about`.
        for row in frame_rows() {
            for contact in &row.contacts {
                if let Some(node) = self.graph.nodes.iter().find_map(|n| match &n.kind {
                    Some(node::Kind::Pin(p)) if p.source == contact.name => Some(&p.name),
                    _ => None,
                }) {
                    return Some((node.clone(), node.clone()));
                }
            }
        }
        None
    }

    /// Whether each part or site filter that a written `about` takes of its
    /// sets is valid and takes no more contacts than it is given as the rows
    /// are placed: refused at the part or set otherwise.
    fn about_parts(&mut self, s: &Symmetry) -> bool {
        let (Some((x, y)), Some(centre)) = (&s.about, s.judged.centres.first()) else {
            return true;
        };
        let mut taken = true;
        for (set, written) in [(&centre.a, x), (&centre.b, y)] {
            match self.about_contacts(set, written) {
                Ok(_) => {}
                Err(AboutContactsError::Part(part, given)) => {
                    let words =
                        self.set_words(&set.of, "contacts", &set.net, written.pins.as_ref());
                    self.fail(
                        part.range,
                        format!(
                            "`{}` takes {} of {words}, of which it is given {given} as the rows \
                             are placed",
                            part.end.word(),
                            part.words()
                        ),
                    );
                    taken = false;
                }
                Err(AboutContactsError::Filter(message)) => {
                    self.fail(written.range, message);
                    taken = false;
                }
            }
        }
        taken
    }

    /// The first contacts of a written `about`'s sets, or of their parts,
    /// as placed, where the rows place both.
    fn written_about(&self, s: &Symmetry) -> Option<(&Contact, &Contact)> {
        let (x, y) = s.about.as_ref()?;
        let centre = s.judged.centres.first()?;
        let a = *self.about_contacts(&centre.a, x).ok()?.first()?;
        let b = *self.about_contacts(&centre.b, y).ok()?.first()?;
        Some((a, b))
    }

    /// The contacts of `set`, which `about` names as `written`, as placed,
    /// left to right: evaluated with the checked pin/site filter machinery and
    /// any written `inner`/`outer` parts.
    fn about_contacts(
        &self,
        set: &Set,
        written: &stick_frontend::variant::ContactSet,
    ) -> Result<Vec<&Contact>, AboutContactsError> {
        let band = self.lines.band(set.of.band);
        let (kinds, _) = super::kinds(&self.variant.thing(band).def, &set.net, set.gate);
        let name = self.variant.thing(band).label.clone().unwrap_or_default();
        let Some(row) = self.placed.row(&name) else {
            return Ok(Vec::new());
        };
        let is_device_row = !matches!(self.variant.thing(band).def, Def::Cells(_));
        let members = self
            .placed
            .select_checked(
                row,
                kinds,
                &set.net,
                set.of.half,
                written.pins.as_ref(),
                is_device_row,
            )
            .map_err(AboutContactsError::Filter)?;
        match set.of.half.filter(|_| !written.parts.is_empty()) {
            Some(half) => contacts::part(&members, half, &written.parts)
                .map_err(|(part, given)| AboutContactsError::Part(part, given)),
            None => Ok(members),
        }
    }

    /// Checks that each pair of columns under `s` whose `over` can't be judged
    /// syntactically by `resolve` — either under a `half_turn` with a written
    /// `about` (whose centre may stand off the frame's axis) when one stands
    /// over a part or pin-filtered set, or under any symmetry when one narrows
    /// `over` with `only`/`without` — stands over contacts at each other's
    /// mirror places, as many as each other, as the rows place them: refused
    /// at the image's `over` otherwise (stick_format.md, "Symmetry").
    fn over_images(&mut self, s: &Symmetry, centre: Option<i64>) {
        let variant = self.variant;
        for &(a, b) in &s.columns {
            let (x, y) = (&variant.column(a).over, &variant.column(b).over);
            let check = |over: &Option<stick_frontend::variant::ContactSet>| {
                over.as_ref()
                    .is_some_and(|o| o.pins.is_some() || (centre.is_some() && !o.parts.is_empty()))
            };
            if !check(x) && !check(y) {
                continue;
            }
            let range = [y, x]
                .into_iter()
                .flatten()
                .find(|o| o.pins.is_some() || (centre.is_some() && !o.parts.is_empty()))
                .map_or(s.range, |o| o.range);
            let found = match (x, y) {
                (Some(x), Some(y)) => match (
                    self.set_contacts(x, "the column"),
                    self.set_contacts(y, "the column"),
                ) {
                    (Ok(p), Ok(q)) => Some((p, q)),
                    // The spine refuses a part that takes none.
                    _ => continue,
                },
                _ => None,
            };
            let mirror = Mirror {
                kind: s.kind,
                centre: if s.kind.swaps_x() {
                    centre.or_else(|| {
                        x.as_ref()
                            .or(y.as_ref())
                            .and_then(|o| self.axis_of_band(o.of.band).map(|axis| 4 * axis))
                    })
                } else {
                    None
                },
                level: s.kind == SymmetryKind::MirrorX,
            };
            let images = found.is_some_and(|(p, q)| contacts_have_bijective_images(&p, &q, mirror));
            if !images {
                let statement = if centre.is_some() {
                    "half_turn, whose centre its `about` gives".to_string()
                } else {
                    s.kind.word().to_string()
                };
                self.fail(
                    range,
                    format!(
                        "{} and {} are images under this {statement}, but the contacts that \
                         their `over` names don't stand at each other's mirror places as the rows \
                         place them",
                        variant.name(a),
                        variant.name(b)
                    ),
                );
            }
        }
    }

    /// The x of the axis of the frame of `band`'s row as placed.
    fn axis_of_band(&self, band: Id) -> Option<i64> {
        let band = self.lines.band(band);
        let name = self.variant.thing(band).label.clone().unwrap_or_default();
        self.placed.row(&name).map(|row| self.placed.axis(row))
    }

    /// The x of the axis of the frame of `set`'s row as placed.
    fn axis(&self, set: &Set) -> Option<i64> {
        self.axis_of_band(set.of.band)
    }

    /// The first contact of `set`, a set that `about` names as `written`,
    /// which gives the centre with the other's; refused at its place where
    /// the rows place none, or where the graph takes it as no pin, as the
    /// lowering finds the centre from the pins of its graph.
    fn written_centre(
        &mut self,
        set: &Set,
        written: &stick_frontend::variant::ContactSet,
    ) -> Option<String> {
        let words = self.set_words(&set.of, "contacts", &set.net, written.pins.as_ref());
        // A part that takes too many is refused before ([`Self::about_parts`]).
        let first = self
            .about_contacts(set, written)
            .ok()?
            .first()
            .map(|c| c.name.clone());
        let Some(first) = first else {
            self.fail(
                written.range,
                format!("`about` names {words}, which are none as the rows are placed"),
            );
            return None;
        };
        let Some(node) = self.pin_nodes.get(&first).cloned() else {
            self.fail(
                written.range,
                format!(
                    "`about` names {words}, whose first contact, {first}, gives the centre, but \
                     nothing takes it: the lowering finds the centre from the pins of its \
                     graph, so a wire, rail or strap must take the contact, or `about` name \
                     another set"
                ),
            );
            return None;
        };
        Some(node)
    }

    /// The contacts of `set` as placed, left to right; none where its row
    /// isn't placed.
    fn contacts_of(&self, set: &Set) -> Vec<&Contact> {
        let variant = self.variant;
        let band = self.lines.band(set.of.band);
        let (kinds, _) = super::kinds(&variant.thing(band).def, &set.net, set.gate);
        let name = variant.thing(band).label.clone().unwrap_or_default();
        match self.placed.row(&name) {
            Some(row) => self.placed.select(row, kinds, &set.net, set.of.half, None),
            None => Vec::new(),
        }
    }

    /// Candidate contacts of `set` for automatic symmetry centre discovery:
    /// default contacts first, followed by any optional site contacts on the
    /// same row, half, kind, and net that are already graph pins.
    fn centre_contacts_of(&self, set: &Set) -> Vec<&Contact> {
        let mut out = self.contacts_of(set);
        let band = self.lines.band(set.of.band);
        let (kinds, _) = super::kinds(&self.variant.thing(band).def, &set.net, set.gate);
        let name = self.variant.thing(band).label.clone().unwrap_or_default();
        let Some(row) = self.placed.row(&name) else {
            return out;
        };
        let axis = self.placed.axis(row);
        let mut seen: BTreeSet<&str> = out.iter().map(|c| c.name.as_str()).collect();
        let mut extras: Vec<&Contact> = row
            .contacts
            .iter()
            .filter(|c| {
                c.optional_site
                    && self.pin_nodes.contains_key(&c.name)
                    && c.kind.as_known().is_some_and(|k| kinds.contains(&k))
                    && contacts::net_of(c) == set.net
                    && match set.of.half {
                        None => true,
                        Some(Half::Left) => window(c).x0 <= axis,
                        Some(Half::Right) => window(c).x1 >= axis,
                    }
                    && !seen.contains(c.name.as_str())
            })
            .collect();
        extras.sort_by_key(|c| {
            let w = window(c);
            w.x0 + w.x1
        });
        for c in extras {
            if seen.insert(c.name.as_str()) {
                out.push(c);
            }
        }
        out
    }

    /// The gaps that the symmetry statements keep each other's images, each
    /// set of two or more held equal, by the rows' names, frame by frame.
    pub(super) fn alike(&self) -> Vec<Statement> {
        let variant = self.variant;
        let mut found = Vec::new();
        for &frame in &variant.frames {
            let bands = gaps::bands(variant, frame);
            let name = |k: usize| variant.thing(bands[k]).label.clone().unwrap_or_default();
            for images in gaps::together(variant, frame, &bands, |s| self.paired(s)) {
                if images.len() < 2 {
                    continue;
                }
                let gaps = images
                    .iter()
                    .map(|&k| AlikeGap {
                        upper: name(k),
                        lower: name(k + 1),
                        ..Default::default()
                    })
                    .collect();
                found.push(Statement {
                    kind: Some(statement::Kind::Alike(Box::new(Alike {
                        gaps,
                        why: ALIKE_WHY.to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
            }
        }
        found
    }

    /// Whether `s`'s correspondence pairs nodes, which holds the gaps that it
    /// keeps each other's images.
    fn paired(&self, s: &Symmetry) -> bool {
        self.paired.contains(&s.range)
    }

    /// The gaps between `rows`' rows, each by the rows above and below it
    /// (`row_gaps::adjacent`), and the sets of them that move together
    /// ([`gaps::together`]), by their places among those gaps; `None` where
    /// the placement states them otherwise.
    #[allow(clippy::type_complexity)]
    fn placed_together(&self, rows: &Rows) -> Option<(Vec<(usize, usize)>, Vec<Vec<usize>>)> {
        let variant = self.variant;
        let placed = &rows.rows;
        let row_frames: Vec<&str> = placed.iter().map(|r| r.frame.as_str()).collect();
        let adjacent = row_gaps::adjacent(&row_frames);
        if adjacent.len() != rows.stated.len() {
            return None;
        }
        let index: BTreeMap<(usize, usize), usize> = adjacent
            .iter()
            .enumerate()
            .map(|(k, &pair)| (pair, k))
            .collect();
        let at: BTreeMap<&str, usize> = placed
            .iter()
            .enumerate()
            .map(|(i, r)| (r.name.as_str(), i))
            .collect();
        let mut together: Vec<Vec<usize>> = Vec::new();
        for &frame in &variant.frames {
            let frame_bands = gaps::bands(variant, frame);
            let row_of = |k: usize| {
                let label = variant.thing(frame_bands[k]).label.clone()?;
                at.get(label.as_str()).copied()
            };
            for images in gaps::together(variant, frame, &frame_bands, |s| self.paired(s)) {
                let set: Vec<usize> = images
                    .iter()
                    .filter_map(|&k| index.get(&(row_of(k)?, row_of(k + 1)?)).copied())
                    .collect();
                if !set.is_empty() {
                    together.push(set);
                }
            }
        }
        Some((adjacent, together))
    }

    /// Refuses each set of gaps that the statements keep each other's images
    /// that holds a pinned one, where the rows place its pinned gaps at
    /// different widths, or another wider than the pinned: the rows place a pinned gap at the
    /// greater of its length and what the rules ask, so two pinned images of
    /// different lengths may stand alike, and the widths as placed are what
    /// is compared. The lowering holds the others, held equal (`Alike`), as
    /// wide as the pinned one. Of a free gap between the two rows of a bound
    /// that a passive row keeps beyond its neighbour, which the lowering
    /// keeps itself (`Rows.beyond`), its least width after the lowering's
    /// discovery is compared (`row_gaps::floor`), not its width as placed,
    /// which the placement may have widened to hold the bound: the lowering
    /// holds the bound with every gap between its rows. And it refuses each
    /// such bound whose gaps the layout holds every one at a width, pinned or
    /// the image of a pinned one, too near together for the bound
    /// (decisions/routing.md, "A passive row's bound beyond its neighbour is
    /// the lowering's, ...").
    pub(super) fn check_pinned(&mut self, rows: &Rows) {
        let variant = self.variant;
        let placed = &rows.rows;
        let Some((adjacent, together)) = self.placed_together(rows) else {
            return;
        };
        let width = |k: usize| {
            let (u, v) = adjacent[k];
            let top = placed[u].envelope.as_option().map_or(0, |e| e.y0);
            let bottom = placed[v].envelope.as_option().map_or(0, |e| e.y1);
            top - bottom
        };
        let pinned = |k: usize| matches!(rows.stated[k].gap, Some(gap::Gap::Nm(_)));
        let name = |k: usize| {
            let (u, v) = adjacent[k];
            format!(
                "the gap between `{}` and `{}`",
                placed[u].name, placed[v].name
            )
        };
        let gap_rows: Vec<row_gaps::Row<'_>> = placed
            .iter()
            .map(|r| {
                let e = r.envelope.as_option();
                row_gaps::Row {
                    name: &r.name,
                    offset: r.offset,
                    bottom: e.map_or(0, |e| e.y0),
                    top: e.map_or(0, |e| e.y1),
                }
            })
            .collect();
        let bounds: Vec<(&str, &str)> = rows
            .beyond
            .iter()
            .map(|b| (b.upper.as_str(), b.lower.as_str()))
            .collect();
        let bounded = row_gaps::bounded(&gap_rows, &adjacent, &bounds);
        // The least width of a gap after the lowering's discovery: as placed,
        // but a free one between a passive row's bound's two rows at least
        // its least and its stated least.
        let least_width = |k: usize| -> i64 {
            let (u, v) = adjacent[k];
            let stated = match rows.stated[k].gap {
                Some(gap::Gap::AtLeast(nm)) => Some(row_gaps::Stated::AtLeast(nm)),
                _ => Some(row_gaps::Stated::Pinned),
            };
            let (upper, lower) = (&gap_rows[u], &gap_rows[v]);
            let floor =
                row_gaps::floor(upper, lower, stated, rows.least.get(k).copied(), bounded[k]);
            i64::try_from(row_gaps::width_at(upper, lower, floor)).unwrap_or(i64::MAX)
        };
        // Where a gap is stated, or, of one that isn't, the statement of the
        // symmetry that holds it.
        let place = |k: usize| -> Span {
            let (u, v) = adjacent[k];
            let names = [placed[u].name.as_str(), placed[v].name.as_str()];
            variant
                .statements
                .iter()
                .find(|st| match st.kind {
                    StatementKind::LeastGap { a, b, .. } | StatementKind::ExactGap { a, b, .. } => {
                        let label = |id: Id| {
                            variant
                                .thing(self.lines.band(id))
                                .label
                                .clone()
                                .unwrap_or_default()
                        };
                        let (x, y) = (label(a), label(b));
                        names.contains(&x.as_str()) && names.contains(&y.as_str()) && x != y
                    }
                    _ => false,
                })
                .map(|st| st.range)
                .unwrap_or_default()
        };
        let mut refused: Vec<(Span, String)> = Vec::new();
        for images in together.iter().filter(|images| images.len() > 1) {
            let held: Vec<usize> = images.iter().copied().filter(|&k| pinned(k)).collect();
            let Some(&first) = held.first() else {
                continue;
            };
            let at = width(first);
            if let Some(&other) = held.iter().find(|&&k| width(k) != at) {
                refused.push((
                    place(other),
                    format!(
                        "the symmetry statements keep {} and {} each other's images, but the rows \
                         place them {} nm and {at} nm apart, which the layout pins: state both \
                         {} nm, or each at least that",
                        name(other),
                        name(first),
                        width(other),
                        width(other).max(at)
                    ),
                ));
                continue;
            }
            for &k in images {
                if !pinned(k) && least_width(k) > at {
                    refused.push((
                        place(k),
                        format!(
                            "the rows place {} {} nm apart, by the rules or its `least_gap`, wider \
                             than its image under the symmetry statements, {}, which the layout \
                             pins at {at} nm: state that one at least {} nm, or let this one widen",
                            name(k),
                            least_width(k),
                            name(first),
                            least_width(k)
                        ),
                    ));
                }
            }
        }
        // Each passive row's bound beyond its neighbour whose gaps the layout
        // holds every one at a width, pinned or the image of a pinned one:
        // the rows between at those widths must stand its two rows as far
        // apart as it asks, as no gap between them may widen to hold it.
        let fixed = |k: usize| -> Option<(i64, usize)> {
            if pinned(k) {
                return Some((width(k), k));
            }
            together
                .iter()
                .find(|images| images.contains(&k))
                .and_then(|images| {
                    let first = *images.iter().find(|&&j| pinned(j))?;
                    Some((width(first), first))
                })
        };
        let at = |name: &str| gap_rows.iter().position(|r| r.name == name);
        for bound in &rows.beyond {
            let (Some(upper), Some(lower)) = (at(&bound.upper), at(&bound.lower)) else {
                continue;
            };
            let span: Vec<usize> = (0..adjacent.len())
                .filter(|&k| upper <= adjacent[k].0 && adjacent[k].1 <= lower)
                .collect();
            let held: Option<Vec<(i64, usize)>> = span.iter().map(|&k| fixed(k)).collect();
            let Some(held) = held.filter(|h| !h.is_empty()) else {
                continue;
            };
            let heights: i128 = (upper + 1..lower)
                .map(|r| i128::from(gap_rows[r].top) - i128::from(gap_rows[r].bottom))
                .sum();
            let have = held.iter().map(|&(w, _)| i128::from(w)).sum::<i128>() + heights;
            let need =
                row_gaps::width_at(&gap_rows[upper], &gap_rows[lower], i128::from(bound.least));
            if have < need {
                let (_, pin) = held[0];
                refused.push((
                    place(pin),
                    format!(
                        "the layout pins every gap between `{}` and `{}`, or holds it the image \
                         of a pinned one, {have} nm between them in all, where {}, {need} nm: \
                         let one of those gaps widen, or pin them wider",
                        bound.upper, bound.lower, bound.reason
                    ),
                ));
            }
        }
        for (range, message) in refused {
            self.fail(range, message);
        }
    }

    /// Refuses each `mirror_y` or `half_turn` statement whose derived equal
    /// gaps (`Alike`) make its paired native pins (and `about`, when its y
    /// axis isn't free) contradictory because image bands between or at them
    /// differ in envelope height.
    ///
    /// Along any contiguous chain of image band pairs `(r_top(t), r_bot(t))`
    /// linked by equal adjacent gaps, the lowering holds
    /// `gap(r_top(t), r_top(t + 1)) == gap(r_bot(t + 1), r_bot(t))`, which
    /// fixes `$row[r_top(t)] + $row[r_bot(t)]` across the chain up to one
    /// shared reference offset. Every paired native pin window (shrunk by the
    /// guaranteed minimum half-width of any segment or via pad landing on it)
    /// and a fixed `about` then project onto intervals for `4 * y_axis`
    /// relative to that reference; disjoint intervals at two different band
    /// pairs that are explained by unequal image row heights cannot hold at
    /// any gap widths.
    pub(super) fn check_image_heights(&mut self, rows: &Rows) {
        let placed = &rows.rows;
        if placed.len() < 2 {
            return;
        }
        let variant = self.variant;
        let has_swapping = variant.frames.iter().any(|&frame| {
            variant
                .frame(frame)
                .symmetry
                .iter()
                .any(|s| s.kind.swaps_y() && self.paired(s))
        });
        if !has_swapping {
            return;
        }

        // Map each correspondence provenance span to its emitted Correspondence.
        let corr_by_span: BTreeMap<(u32, u32), &Correspondence> = self
            .correspondences
            .iter()
            .zip(&self.graph.correspondences)
            .map(|(orig, corr)| ((orig.start, orig.end), corr))
            .collect();

        // Map each placed row name to its index, and collect adjacent pairs
        // within each frame.
        let row_frames: Vec<&str> = placed.iter().map(|r| r.frame.as_str()).collect();
        let adjacent: BTreeSet<(usize, usize)> =
            row_gaps::adjacent(&row_frames).into_iter().collect();
        let row_at: BTreeMap<&str, usize> = placed
            .iter()
            .enumerate()
            .map(|(i, r)| (r.name.as_str(), i))
            .collect();

        // Map each native pin source name to its placed row index, terminal
        // rectangle and layer (reading `Rows.pins`/`Rows.anchors`, with a
        // fallback to each row's contacts and rail for synthetic rows).
        let anchor_row: BTreeMap<&str, usize> = rows
            .anchors
            .iter()
            .filter_map(|a| Some((a.name.as_str(), *row_at.get(a.row.as_str())?)))
            .collect();

        // Rows whose gate heads are named by a `head_cuts` join will be
        // re-placed in `draw/lowering.rs` once the expansion's single-cut
        // statements are applied, which can change their envelope height and
        // gate pin windows; conservatively skip any span containing one.
        let mut head_cut_rows: BTreeSet<usize> = BTreeSet::new();
        for g in written::gate_joins(variant) {
            if g.head_cuts.is_none() {
                continue;
            }
            let band = self.lines.band(g.of.band);
            if let Some(label) = variant.thing(band).label.as_deref()
                && let Some(&r_idx) = row_at.get(label)
            {
                head_cut_rows.insert(r_idx);
            }
            for head in self.join_heads.get(&g.range).into_iter().flatten() {
                if let Some(&r_idx) = anchor_row.get(head.as_str()) {
                    head_cut_rows.insert(r_idx);
                }
            }
        }
        let mut pin_terminal: BTreeMap<&str, (usize, (i64, i64), &str)> = BTreeMap::new();
        for pin in &rows.pins {
            if let (Some(&r_idx), Some(shape)) =
                (anchor_row.get(pin.name.as_str()), pin.shape.as_option())
                && let Some(rect) = shape.rect.as_option()
            {
                pin_terminal.insert(
                    pin.name.as_str(),
                    (r_idx, (rect.y0, rect.y1), shape.layer.as_str()),
                );
            }
        }
        for (r_idx, row) in placed.iter().enumerate() {
            for c in row.contacts.iter().chain(row.rail.as_option()) {
                if !pin_terminal.contains_key(c.name.as_str())
                    && let Some(shape) = c.shape.as_option()
                    && let Some(rect) = shape.rect.as_option()
                {
                    pin_terminal.insert(
                        c.name.as_str(),
                        (r_idx, (rect.y0, rect.y1), shape.layer.as_str()),
                    );
                }
            }
        }

        // Map graph Pin nodes to their source, and Via nodes with `at` to their
        // anchored Pin node.
        let mut pin_source: BTreeMap<&str, &str> = BTreeMap::new();
        let mut via_at: BTreeMap<&str, &str> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Pin(p)) => {
                    pin_source.insert(p.name.as_str(), p.source.as_str());
                }
                Some(node::Kind::Via(v)) => {
                    if let Some(at) = v.at.as_deref() {
                        via_at.insert(v.name.as_str(), at);
                    }
                }
                _ => {}
            }
        }

        // Minimum guaranteed y half-pad on each Pin node's native layer,
        // matching `graph_footprints::segment_footprints` (`placing::wide`) and
        // `PdkLayers.pads` (1-cut minimum pad side).
        let grid = i128::from(self.pdk.grid);
        let seg_half = |layer: &str, seg_width: i64| -> i128 {
            let raw = if seg_width > 0 {
                seg_width
            } else {
                self.pdk.min_widths.get(layer).copied().unwrap_or(0)
            };
            if raw <= 0 {
                return 0;
            }
            let raw = i128::from(raw);
            let wide = if grid > 0 {
                let step = 2 * grid;
                ((raw + step - 1) / step) * step
            } else {
                raw
            };
            wide / 2
        };
        let mut pin_half: BTreeMap<&str, i128> = BTreeMap::new();
        for seg in &self.graph.segments {
            for end in [seg.start.as_str(), seg.end.as_str()] {
                let pin_name = if pin_source.contains_key(end) {
                    Some(end)
                } else {
                    via_at.get(end).copied()
                };
                if let Some(pin_name) = pin_name
                    && let Some(&source) = pin_source.get(pin_name)
                    && let Some(&(_, _, layer)) = pin_terminal.get(source)
                    && layer == seg.layer
                {
                    let half = seg_half(&seg.layer, seg.width);
                    let entry = pin_half.entry(pin_name).or_insert(0);
                    *entry = (*entry).max(half);
                }
            }
        }
        for n in &self.graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind
                && let Some(pin_name) = v.at.as_deref()
                && let Some(&source) = pin_source.get(pin_name)
                && let Some(&(_, _, layer)) = pin_terminal.get(source)
                && layer == v.bottom
                && let Some(&(side, end)) = self.pdk.pads.get(v.bottom.as_str())
            {
                let half = i128::from(side.min(end)).max(0) / 2;
                let entry = pin_half.entry(pin_name).or_insert(0);
                *entry = (*entry).max(half);
            }
        }

        // Propagate guaranteed y-equality across `Via.at` and horizontal
        // `LEFT`/`RIGHT` segments so any node rigidly level with a native pin
        // inherits its row-local y window.
        let mut parent: BTreeMap<&str, &str> = BTreeMap::new();
        for &p in pin_source.keys() {
            parent.insert(p, p);
        }
        for (&v, &p) in &via_at {
            parent.entry(v).or_insert(v);
            parent.entry(p).or_insert(p);
        }
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::LEFT | SegmentDir::RIGHT)
            ) {
                parent
                    .entry(seg.start.as_str())
                    .or_insert(seg.start.as_str());
                parent.entry(seg.end.as_str()).or_insert(seg.end.as_str());
            }
        }
        fn find_str<'a>(parent: &mut BTreeMap<&'a str, &'a str>, mut cur: &'a str) -> &'a str {
            let mut trail = Vec::new();
            while let Some(&p) = parent.get(cur) {
                if p == cur {
                    break;
                }
                trail.push(cur);
                cur = p;
            }
            for node in trail {
                parent.insert(node, cur);
            }
            cur
        }
        fn unite_str<'a>(parent: &mut BTreeMap<&'a str, &'a str>, a: &'a str, b: &'a str) {
            let (ra, rb) = (find_str(parent, a), find_str(parent, b));
            if ra != rb {
                let (root, merged) = if ra <= rb { (ra, rb) } else { (rb, ra) };
                parent.insert(merged, root);
            }
        }
        for (&v, &p) in &via_at {
            unite_str(&mut parent, v, p);
        }
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::LEFT | SegmentDir::RIGHT)
            ) {
                unite_str(&mut parent, seg.start.as_str(), seg.end.as_str());
            }
        }

        // For each y-equivalence class, store the intersected row-local
        // `[lo, hi]` y-window per row index. Skip individual pins whose own
        // shrunk window is already empty (so pin-too-narrow errors stay theirs).
        let mut class_windows: BTreeMap<&str, BTreeMap<usize, (i128, i128)>> = BTreeMap::new();
        for (&pin_name, &source) in &pin_source {
            let Some(&(r_idx, (y0, y1), _)) = pin_terminal.get(source) else {
                continue;
            };
            let half = pin_half.get(pin_name).copied().unwrap_or(0);
            let offset = i128::from(placed[r_idx].offset);
            let lo = i128::from(y0) + half - offset;
            let hi = i128::from(y1) - half - offset;
            if lo > hi {
                continue;
            }
            let root = find_str(&mut parent, pin_name);
            class_windows
                .entry(root)
                .or_default()
                .entry(r_idx)
                .and_modify(|(cur_lo, cur_hi)| {
                    *cur_lo = (*cur_lo).max(lo);
                    *cur_hi = (*cur_hi).min(hi);
                })
                .or_insert((lo, hi));
        }

        // Row-local envelope bottom (`e0`) and top (`e1`).
        let envelope_of = |r_idx: usize| -> Option<(i128, i128)> {
            let row = &placed[r_idx];
            let env = row.envelope.as_option()?;
            let off = i128::from(row.offset);
            Some((i128::from(env.y0) - off, i128::from(env.y1) - off))
        };

        let mut refused: Vec<(Span, String)> = Vec::new();
        for &frame in &variant.frames {
            let bands = gaps::bands(variant, frame);
            let place: BTreeMap<Id, usize> =
                bands.iter().enumerate().map(|(k, &b)| (b, k)).collect();
            let row_of_band = |k: usize| -> Option<usize> {
                let label = variant.thing(bands[k]).label.as_deref()?;
                row_at.get(label).copied()
            };

            for s in &variant.frame(frame).symmetry {
                if !s.kind.swaps_y() || !self.paired(s) {
                    continue;
                }
                let Some(&corr) = corr_by_span.get(&(s.range.start, s.range.end)) else {
                    continue;
                };
                let mut image: BTreeMap<Id, Id> = BTreeMap::new();
                for &(a, b) in &s.judged.lines {
                    image.insert(a, b);
                    image.insert(b, a);
                }
                // Image band pairs `(k, k')` with `k <= k'`, ordered outer to
                // inner, that have placed rows with envelopes.
                let mut pairs: Vec<(usize, usize, usize, usize)> = Vec::new();
                for (k, &band) in bands.iter().enumerate() {
                    let Some(&k_img) = image.get(&band).and_then(|img| place.get(img)) else {
                        continue;
                    };
                    if k > k_img {
                        continue;
                    }
                    let (Some(r_top), Some(r_bot)) = (row_of_band(k), row_of_band(k_img)) else {
                        continue;
                    };
                    if envelope_of(r_top).is_none() || envelope_of(r_bot).is_none() {
                        continue;
                    }
                    pairs.push((k, k_img, r_top, r_bot));
                }
                if pairs.len() < 2 {
                    continue;
                }

                // Partition into maximal runs where consecutive band pairs are
                // linked by a distinct pair of adjacent gaps held equal by
                // `Alike`.
                let mut run_start = 0;
                while run_start < pairs.len() {
                    let mut run_end = run_start + 1;
                    while run_end < pairs.len() {
                        let (k0, k0_img, r0_top, r0_bot) = pairs[run_end - 1];
                        let (k1, k1_img, r1_top, r1_bot) = pairs[run_end];
                        let linked = k1 == k0 + 1
                            && k1_img + 1 == k0_img
                            && adjacent.contains(&(r0_top, r1_top))
                            && adjacent.contains(&(r1_bot, r0_bot))
                            && (r0_top, r1_top) != (r1_bot, r0_bot);
                        if !linked {
                            break;
                        }
                        run_end += 1;
                    }
                    let run = &pairs[run_start..run_end];
                    run_start = run_end;
                    if run.len() < 2 {
                        continue;
                    }

                    // Express `S(t) = $row[r_top(t)] + $row[r_bot(t)]` as
                    // `S_ref + shift[t]` with `S_ref = S(run.len() - 1)`:
                    //   S(t) - S(t + 1) = (e1(r_top(t+1)) + e0(r_bot(t+1)))
                    //                   - (e0(r_top(t))   + e1(r_bot(t))).
                    let mut shift = vec![0i128; run.len()];
                    for t in (0..run.len() - 1).rev() {
                        let (_, _, r_top_t, r_bot_t) = run[t];
                        let (_, _, r_top_n, r_bot_n) = run[t + 1];
                        let (e0_top_t, _) = envelope_of(r_top_t).expect("checked envelope");
                        let (_, e1_bot_t) = envelope_of(r_bot_t).expect("checked envelope");
                        let (_, e1_top_n) = envelope_of(r_top_n).expect("checked envelope");
                        let (e0_bot_n, _) = envelope_of(r_bot_n).expect("checked envelope");
                        shift[t] = shift[t + 1] + (e1_top_n + e0_bot_n) - (e0_top_t + e1_bot_t);
                    }

                    let mut pair_to_t: BTreeMap<(usize, usize), usize> = BTreeMap::new();
                    for (t, &(_, _, r_top, r_bot)) in run.iter().enumerate() {
                        let key = if r_top <= r_bot {
                            (r_top, r_bot)
                        } else {
                            (r_bot, r_top)
                        };
                        pair_to_t.insert(key, t);
                    }

                    // Collect intervals for `4 * y_axis - 2 * S_ref` per band
                    // pair index `t`, merging bounds at each `t`.
                    let mut per_t: BTreeMap<usize, (i128, i128)> = BTreeMap::new();
                    let mut record = |t: usize, lo: i128, hi: i128| {
                        per_t
                            .entry(t)
                            .and_modify(|(cur_lo, cur_hi)| {
                                *cur_lo = (*cur_lo).max(lo);
                                *cur_hi = (*cur_hi).min(hi);
                            })
                            .or_insert((lo, hi));
                    };

                    let free_y = corr.free.iter().any(|a| a.as_known() == Some(Axis::Y));
                    if !free_y
                        && let Some(about) = corr.about.as_option()
                        && let (Some(&sa), Some(&sb)) = (
                            pin_source.get(about.first.as_str()),
                            pin_source.get(about.second.as_str()),
                        )
                        && let (Some(&(ra, (ay0, ay1), _)), Some(&(rb, (by0, by1), _))) =
                            (pin_terminal.get(sa), pin_terminal.get(sb))
                    {
                        let key = if ra <= rb { (ra, rb) } else { (rb, ra) };
                        if let Some(&t) = pair_to_t.get(&key) {
                            let val = (i128::from(ay0) + i128::from(ay1))
                                + (i128::from(by0) + i128::from(by1))
                                - 2 * i128::from(placed[ra].offset)
                                - 2 * i128::from(placed[rb].offset)
                                + 2 * shift[t];
                            record(t, val, val);
                        }
                    }

                    for pair in &corr.pairs {
                        let a_root = parent
                            .contains_key(pair.first.as_str())
                            .then(|| find_str(&mut parent, pair.first.as_str()));
                        let b_root = parent
                            .contains_key(pair.second.as_str())
                            .then(|| find_str(&mut parent, pair.second.as_str()));
                        let (Some(a_root), Some(b_root)) = (a_root, b_root) else {
                            continue;
                        };
                        let (Some(a_wins), Some(b_wins)) =
                            (class_windows.get(a_root), class_windows.get(b_root))
                        else {
                            continue;
                        };
                        for (&ra, &(la, ha)) in a_wins {
                            if la > ha {
                                continue;
                            }
                            for (&rb, &(lb, hb)) in b_wins {
                                if lb > hb {
                                    continue;
                                }
                                let key = if ra <= rb { (ra, rb) } else { (rb, ra) };
                                if let Some(&t) = pair_to_t.get(&key) {
                                    let lo = 2 * (la + lb + shift[t]);
                                    let hi = 2 * (ha + hb + shift[t]);
                                    record(t, lo, hi);
                                }
                            }
                        }
                    }

                    // Keep only band pairs whose own pin bounds are mutually
                    // consistent, then find minimal cross-band spans whose
                    // contradiction is explained by unequal image row heights
                    // (checking the signed contribution of intervening rows so
                    // cancelling height differences aren't blamed, and skipping
                    // any span whose row geometry `head_cuts` will re-place).
                    let consistent: Vec<(usize, i128, i128)> = per_t
                        .into_iter()
                        .filter(|&(_, (lo, hi))| lo <= hi)
                        .map(|(t, (lo, hi))| (t, lo, hi))
                        .collect();
                    let height_of = |r_idx: usize| -> i128 {
                        let (e0, e1) = envelope_of(r_idx).expect("checked envelope");
                        e1 - e0
                    };
                    let mut prefix_diff = vec![0i128; run.len() + 1];
                    let mut prefix_head_cut = vec![0usize; run.len() + 1];
                    for (t, &(_, _, r_top, r_bot)) in run.iter().enumerate() {
                        prefix_diff[t + 1] = prefix_diff[t] + (height_of(r_top) - height_of(r_bot));
                        let touched = usize::from(
                            head_cut_rows.contains(&r_top) || head_cut_rows.contains(&r_bot),
                        );
                        prefix_head_cut[t + 1] = prefix_head_cut[t] + touched;
                    }
                    let endpoint_contrib = |t: usize, dir: i128| -> i128 {
                        let (_, _, r_top, r_bot) = run[t];
                        (2 * dir * (height_of(r_top) - height_of(r_bot))).max(0)
                    };
                    // For each `t_outer`, only the tightest conflicting
                    // `t_inner` can be minimal.
                    let mut min_right: BTreeMap<usize, (usize, i128)> = BTreeMap::new();
                    for &(t_i, lo_i, _) in &consistent {
                        for &(t_j, _, hi_j) in &consistent {
                            if t_i == t_j || lo_i <= hi_j {
                                continue;
                            }
                            let excess = lo_i - hi_j;
                            let (t_outer, t_inner) = (t_i.min(t_j), t_i.max(t_j));
                            if prefix_head_cut[t_inner + 1] > prefix_head_cut[t_outer] {
                                continue;
                            }
                            // Interior rows strictly between `t_outer` and
                            // `t_inner` shift `lo_outer - hi_inner` by
                            // `+2 * sum(H_top - H_bot)` and `lo_inner - hi_outer`
                            // by `-2 * sum(H_top - H_bot)`. Mirror-oriented
                            // endpoints shift in the same direction by at most
                            // `max(0, 2 * dir * (H_top - H_bot))`.
                            let dir: i128 = if t_i < t_j { 1 } else { -1 };
                            let signed_interior = prefix_diff[t_inner] - prefix_diff[t_outer + 1];
                            let interior_contrib = 2 * dir * signed_interior;
                            let max_explained = interior_contrib
                                + endpoint_contrib(t_outer, dir)
                                + endpoint_contrib(t_inner, dir);
                            if max_explained < excess {
                                continue;
                            }
                            min_right
                                .entry(t_outer)
                                .and_modify(|cur| {
                                    if t_inner < cur.0 {
                                        *cur = (t_inner, dir);
                                    }
                                })
                                .or_insert((t_inner, dir));
                        }
                    }

                    // Retain only minimal spans (no strictly contained span
                    // with `t_outer < c < d <= t_inner`) in a single reverse
                    // sweep, then format the contributing unequal rows inside
                    // each span.
                    let mut minimal: Vec<(usize, usize, i128)> = Vec::new();
                    let mut best_right = usize::MAX;
                    for (&t_outer, &(t_inner, dir)) in min_right.iter().rev() {
                        if t_inner < best_right {
                            best_right = t_inner;
                            minimal.push((t_outer, t_inner, dir));
                        }
                    }
                    minimal.reverse();
                    let format_pair = |u: usize, v: usize| -> String {
                        if u == v {
                            format!("`{}`", placed[u].name)
                        } else {
                            format!("`{}`/`{}`", placed[u].name, placed[v].name)
                        }
                    };
                    for (t_outer, t_inner, dir) in minimal {
                        let (_, _, a_top, a_bot) = run[t_outer];
                        let (_, _, b_top, b_bot) = run[t_inner];
                        let include_interior =
                            2 * dir * (prefix_diff[t_inner] - prefix_diff[t_outer + 1]) > 0;
                        let rows_text: Vec<String> = (t_outer..=t_inner)
                            .filter(|&t| {
                                if t == t_outer {
                                    endpoint_contrib(t_outer, dir) > 0
                                } else if t == t_inner {
                                    endpoint_contrib(t_inner, dir) > 0
                                } else {
                                    include_interior && height_of(run[t].2) != height_of(run[t].3)
                                }
                            })
                            .map(|t| {
                                let (_, _, r_top, r_bot) = run[t];
                                format!(
                                    "`{}` ({} nm) and `{}` ({} nm)",
                                    placed[r_top].name,
                                    height_of(r_top),
                                    placed[r_bot].name,
                                    height_of(r_bot),
                                )
                            })
                            .collect();
                        if rows_text.is_empty() {
                            continue;
                        }
                        refused.push((
                            s.range,
                            format!(
                                "this {} holds image gaps between its bands equal, so {} and {} \
                                 can't share a mirror height while its image rows differ in \
                                 height: {}: give them equal heights (for instance by splitting \
                                 unpaired devices across both halves) or move devices without an \
                                 image out of them",
                                s.kind.word(),
                                format_pair(a_top, a_bot),
                                format_pair(b_top, b_bot),
                                rows_text.join(", "),
                            ),
                        ));
                    }
                }
            }
        }

        for (range, message) in refused {
            self.fail(range, message);
        }
    }

    /// Refuses each matched group that asks for a common centroid or equal
    /// second moments whose centroids the gaps that the lowering derives on
    /// `rows` could move apart: a gap that widens moves the rows on one
    /// side of it against the others, and the members' centroids by each
    /// one's share of its places there, apart where the shares differ. Gaps
    /// that the statements keep each other's images ([`gaps::together`])
    /// widen together, as the lowering holds them equal, by the shares
    /// summed, and a pinned one holds its images. Where frames stand side by
    /// side, a gap between a frame's rows moves its rows away from its
    /// aligned row against every other frame's, and a gap between frames
    /// moves the frames right of it, where the lowering may widen it or any
    /// gap that moves it, as a pinned one is set again between the frames
    /// at their new heights. A group of two members of one size, each in a
    /// single row of its own, is not judged (`centroids::uncentred`).
    pub(super) fn check_centroids(&mut self, rows: &Rows, facts: &Facts) {
        let variant = self.variant;
        let placed = &rows.rows;
        let free: Vec<bool> = rows
            .stated
            .iter()
            .map(|g| matches!(g.gap, Some(gap::Gap::AtLeast(_))))
            .collect();
        let frames_free: Vec<bool> = rows
            .frame_gaps
            .iter()
            .map(|g| matches!(g.gap, Some(gap::Gap::AtLeast(_))))
            .collect();
        // A subcell that holds some of a group's units and not all is
        // refused apart from the shares across its gaps, which its own
        // guard can't judge, even where its rows hold the group in one row.
        self.check_partial(rows, facts, &free);
        if !free.iter().chain(&frames_free).any(|&f| f) {
            return;
        }
        // Each placed row's band, and the places of each device in it.
        let bands: BTreeMap<String, Id> = variant
            .frames
            .iter()
            .flat_map(|&frame| gaps::bands(variant, frame))
            .filter_map(|band| variant.thing(band).label.clone().map(|l| (l, band)))
            .collect();
        // Each row's count of each device, as the procedural host's guard
        // counts it (layout/procedural/centroids.rs): a row of transistors'
        // places; a row of capacitor units' its occupied places; a row of a
        // capacitor its units; and a row of cells that places a subcell,
        // its part's subtree's, a MOSFET's fingers and a capacitor's units,
        // its part's count of one that it draws in part, some units and not
        // all, and every unit of one that it draws whole, as the guard reads
        // each member's share of its own count.
        let places: Vec<BTreeMap<String, i64>> = placed
            .iter()
            .map(|row| {
                let mut counts = BTreeMap::new();
                match bands.get(&row.name).map(|&b| &variant.thing(b).def) {
                    Some(Def::Row(r)) => {
                        for device in r.pattern.devices() {
                            *counts.entry(device.clone()).or_insert(0) += 1;
                        }
                    }
                    // A row of capacitor units' occupied places, each one
                    // unit, whatever its turn, as the host's guard counts
                    // them, not each capacitor's whole multiplier.
                    Some(Def::CapacitorUnits(u)) => {
                        for place in u
                            .pattern
                            .devices()
                            .filter(|p| p.as_str() != rows::declarations::EMPTY_PLACE)
                        {
                            *counts.entry(place.clone()).or_insert(0) += 1;
                        }
                    }
                    Some(Def::Capacitors(c)) => {
                        let names: BTreeSet<&String> = c.pattern.devices().collect();
                        for name in names {
                            let whole = facts.units.get(name).copied().unwrap_or(0);
                            *counts.entry(name.clone()).or_insert(0) += whole;
                        }
                    }
                    Some(Def::Cells(cells)) => {
                        let part = cells.subcell.as_deref().and_then(|s| variant.callee(s));
                        if let Some(part) = part {
                            for device in &part.devices {
                                let Some(&whole) = facts.units.get(device) else {
                                    continue;
                                };
                                let held = part.holds(device, whole);
                                if held > 0 {
                                    *counts.entry(device.clone()).or_insert(0) += held;
                                }
                            }
                        }
                    }
                    _ => {}
                }
                counts
            })
            .collect();
        let row_frames: Vec<&str> = placed.iter().map(|r| r.frame.as_str()).collect();
        let names: Vec<&str> = placed.iter().map(|r| r.name.as_str()).collect();
        let Some((adjacent, together)) = self.placed_together(rows) else {
            return;
        };
        let frame_names: Vec<&str> = rows.frames.iter().map(|f| f.name.as_str()).collect();
        let align = rows.align.as_option().map(align_of);
        let groups: Vec<&[String]> = facts
            .groups
            .iter()
            .filter(|g| g.common_centroid || g.equal_second_moments)
            .map(|g| g.members.as_slice())
            .collect();
        // Each counted device's size, from the circuit, as the host's guard
        // reads it (layout/procedural/centroids.rs, `sizes`).
        let sizes: BTreeMap<String, centroids::Size> = (facts.unit_sizes.iter())
            .filter_map(|(name, unit)| {
                let units = *facts.units.get(name)?;
                let size = centroids::Size {
                    cell: unit.cell.clone(),
                    width: unit.width,
                    length: unit.length,
                    units,
                };
                Some((name.clone(), size))
            })
            .collect();
        let placement = centroids::Placement {
            names: &names,
            row_frames: &row_frames,
            places: &places,
            adjacent: &adjacent,
            free: &free,
            frame_names: &frame_names,
            frames_free: &frames_free,
            align: align.as_ref(),
            together: &together,
            sizes: &sizes,
        };
        let range_of = |row: usize| {
            bands
                .get(&placed[row].name)
                .map_or(Span::default(), |&b| variant.thing(b).range)
        };
        let mut refused: Vec<(Span, String)> = Vec::new();
        for found in centroids::uncentred(&placement, &groups) {
            match found {
                centroids::Uncentred::Rows {
                    members,
                    top,
                    bottom,
                    gaps,
                } => {
                    let (top_name, bottom_name) = (&placed[top].name, &placed[bottom].name);
                    let listed: Vec<String> = gaps
                        .iter()
                        .map(|&k| {
                            format!(
                                "{} to {}",
                                placed[adjacent[k].0].name, placed[adjacent[k].1].name
                            )
                        })
                        .collect();
                    let (which, those) = if gaps.len() == 1 {
                        (format!("gap {}", listed[0]), "that gap")
                    } else {
                        (format!("gaps {}", listed.join(", ")), "those gaps")
                    };
                    refused.push((
                        range_of(top),
                        format!(
                            "{members} stand in rows `{top_name}` to `{bottom_name}` in unequal \
                             shares, and the lowering derives the {which}, which could move the \
                             members' centroids apart, as no symmetry statement pairs each with \
                             an image that moves them back: state {those} (`exact_gap`), or place \
                             each member alike in each row and its image and state `mirror_y` (or \
                             `half_turn`) within [{top_name}, {bottom_name}] over points drawn \
                             alike, which keeps the gaps that it derives each other's images"
                        ),
                    ));
                }
                centroids::Uncentred::Frames {
                    members,
                    first,
                    frame: k,
                    movers,
                    derived,
                } => {
                    let movers: Vec<String> = movers
                        .iter()
                        .map(|m| match *m {
                            centroids::Mover::Frames(j) => {
                                format!("frames {} to {}", frame_names[j], frame_names[j + 1])
                            }
                            centroids::Mover::Rows(j) => format!(
                                "{} to {}",
                                placed[adjacent[j].0].name, placed[adjacent[j].1].name
                            ),
                        })
                        .collect();
                    let how = if derived {
                        "the lowering derives that gap"
                    } else {
                        "the rules between the frames set that pinned gap again at the heights \
                         where the lowering places them"
                    };
                    refused.push((
                        range_of(first),
                        format!(
                            "{members} stand on both sides of the gap between frames {} and {} in \
                             unequal shares, and {how}, which could move the members' centroids \
                             apart: state as numbers the gaps that move it ({}), or place each \
                             member's share of its places on each side of it alike",
                            frame_names[k],
                            frame_names[k + 1],
                            movers.join(", ")
                        ),
                    ));
                }
            }
        }
        for (range, message) in refused {
            self.fail(range, message);
        }
    }
}

impl Expander<'_> {
    /// Refuses this diagram, a subcell's, where its part holds some of a
    /// matched group's units and not all, a group that asks for a common
    /// centroid or equal second moments whose members are MOSFETs or
    /// capacitors, and a gap between its rows may widen or its frames stand
    /// side by side, as the procedural host refuses a script's subcell
    /// (layout/procedural/centroids.rs, `partial`), both by the shared
    /// guard's calculation (`placed::centroids::partial`): its own guard can't
    /// judge a gap that moves its rows and every row beyond it in its
    /// placer, which it doesn't see, and its placer sees it as one count.
    /// What its subtree holds of a member is its part's count of a
    /// capacitor that it draws in part, some units and not all, and every
    /// unit or finger of one that its part names whole (`Part::holds`).
    fn check_partial(&mut self, rows: &Rows, facts: &Facts, free: &[bool]) {
        let variant = self.variant;
        let Some(part) = variant.part.as_ref() else {
            return;
        };
        let placed = &rows.rows;
        let row_frames: Vec<&str> = placed.iter().map(|r| r.frame.as_str()).collect();
        let adjacent = row_gaps::adjacent(&row_frames);
        let free: Vec<bool> = adjacent.iter().zip(free).map(|(_, &f)| f).collect();
        let groups: Vec<&[String]> = (facts.groups.iter())
            .filter(|g| g.common_centroid || g.equal_second_moments)
            .map(|g| g.members.as_slice())
            .collect();
        let held = |device: &str, whole: i64| part.holds(device, whole);
        let range = variant
            .frames
            .first()
            .map_or(Span::default(), |&f| variant.thing(f).range);
        let mut refused = Vec::new();
        for found in centroids::partial(&groups, &facts.units, &held, &free, rows.frames.len()) {
            let members = groups[found.group];
            // A group is of one kind, as the intents' validation holds it.
            let what = match facts.devices.get(&members[0]).map(|d| d.kind) {
                Some(DeviceKind::Capacitor) => "units",
                _ => "fingers",
            };
            let gaps: Vec<String> = (found.gaps.iter())
                .map(|&k| {
                    format!(
                        "{} to {}",
                        placed[adjacent[k].0].name, placed[adjacent[k].1].name
                    )
                })
                .collect();
            let mut moves = Vec::new();
            if !gaps.is_empty() {
                moves.push(format!(
                    "the lowering derives the {} {}",
                    if gaps.len() == 1 { "gap" } else { "gaps" },
                    gaps.join(", ")
                ));
            }
            if found.frames {
                moves.push("its frames stand side by side".to_string());
            }
            refused.push(format!(
                "the subcell `{}` draws {} of the {} {what} of the group {}, some and not all, and \
                 {}, which would move its {what} against the group's others outside it, where \
                 its placer's guard sees it as one count: a subcell that holds some of a group's \
                 units and not all states every gap between its rows (`exact_gap`) and has one \
                 frame",
                part.name,
                found.held,
                found.total,
                circuit_references::group(members),
                moves.join(", and ")
            ));
        }
        for message in refused {
            self.fail(range, message);
        }
    }
}

/// The placed rows' alignment as the rows' crate reads it.
fn align_of(align: &placed_rust_proto::ledare::rows::Align) -> placed::Align {
    use placed_rust_proto::ledare::rows::align;
    match &align.align {
        Some(align::Align::Side(side)) if side.as_known() == Some(align::Side::BOTTOM) => {
            placed::Align::Bottom
        }
        Some(align::Align::Rows(named)) => placed::Align::Named(named.rows.clone()),
        Some(align::Align::Links(links)) => placed::Align::Links(
            links
                .links
                .iter()
                .filter_map(|link| {
                    Some(placed::AlignLink {
                        frame: usize::try_from(link.frame).ok()?,
                        reference: usize::try_from(link.reference).ok()?,
                        row: link.row.clone(),
                        ref_row: link.ref_row.clone(),
                    })
                })
                .collect(),
        ),
        _ => placed::Align::Top,
    }
}

#[cfg(test)]
mod exact_region_symmetry_tests {
    use super::*;

    fn proto_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
        Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }
    }

    fn u_region(
        x0: i64,
        y0: i64,
        inverted: bool,
        split_crossbar: bool,
    ) -> physical_interface::Region {
        // Width 1000, height 500, thickness 100.
        let w = 1000;
        let h = 500;
        let t = 100;
        let bar_y0 = if inverted { y0 + h - t } else { y0 };
        let bar_y1 = bar_y0 + t;
        let mut rects = vec![(x0, y0, x0 + t, y0 + h), (x0 + w - t, y0, x0 + w, y0 + h)];
        if split_crossbar {
            rects.push((x0, bar_y0, x0 + 450, bar_y1));
            rects.push((x0 + 450, bar_y0, x0 + w, bar_y1));
        } else {
            rects.push((x0, bar_y0, x0 + w, bar_y1));
        }
        let mut acc = physical_interface::Region::empty();
        for (a, b, c, d) in rects {
            let piece = physical_interface::Region::from_bounds(a, b, c, d).expect("piece");
            acc = acc.union(&piece);
        }
        acc
    }

    fn l_missing_leg(x0: i64, y0: i64, inverted: bool) -> physical_interface::Region {
        // Same 1000×500 bounding box as `u_region`, missing the right vertical leg.
        let w = 1000;
        let h = 500;
        let t = 100;
        let bar_y0 = if inverted { y0 + h - t } else { y0 };
        let bar_y1 = bar_y0 + t;
        let left = physical_interface::Region::from_bounds(x0, y0, x0 + t, y0 + h).expect("left");
        let bar = physical_interface::Region::from_bounds(x0, bar_y0, x0 + w, bar_y1).expect("bar");
        left.union(&bar)
    }

    #[test]
    fn exact_region_symmetry_accepts_split_crossbar_and_rejects_missing_leg() {
        // MirrorX about x = 0: left U at [-1500, -500] × [0, 500], right U at [500, 1500] × [0, 500].
        let w_left = proto_rect(-1500, 0, -500, 500);
        let w_right = proto_rect(500, 0, 1500, 500);
        let u_left = u_region(-1500, 0, true, false);
        let u_right_split = u_region(500, 0, true, true);
        let l_right_missing = l_missing_leg(500, 0, true);
        let mx = Mirror {
            centre: Some(0),
            level: true,
            kind: SymmetryKind::MirrorX,
        };
        assert!(images(
            &w_left,
            Some(&u_left),
            "m3",
            &w_right,
            Some(&u_right_split),
            "m3",
            mx,
        ));
        assert!(!images(
            &w_left,
            Some(&u_left),
            "m3",
            &w_right,
            Some(&l_right_missing),
            "m3",
            mx,
        ));

        // MirrorY: bottom upright U at [0, 1000] × [0, 500], top inverted U at [0, 1000] × [1200, 1700].
        let w_bot = proto_rect(0, 0, 1000, 500);
        let w_top = proto_rect(0, 1200, 1000, 1700);
        let u_bot = u_region(0, 0, false, false);
        let u_top_split = u_region(0, 1200, true, true);
        let u_top_unflipped = u_region(0, 1200, false, false);
        let l_top_missing = l_missing_leg(0, 1200, true);
        let my = Mirror {
            centre: None,
            level: false,
            kind: SymmetryKind::MirrorY,
        };
        assert!(images(
            &w_bot,
            Some(&u_bot),
            "m3",
            &w_top,
            Some(&u_top_split),
            "m3",
            my,
        ));
        assert!(!images(
            &w_bot,
            Some(&u_bot),
            "m3",
            &w_top,
            Some(&u_top_unflipped),
            "m3",
            my,
        ));
        assert!(!images(
            &w_bot,
            Some(&u_bot),
            "m3",
            &w_top,
            Some(&l_top_missing),
            "m3",
            my,
        ));

        // HalfTurn about x = 0: bottom-left upright U at [-1500, -500] × [0, 500],
        // top-right inverted U at [500, 1500] × [1200, 1700].
        let w_bl = proto_rect(-1500, 0, -500, 500);
        let w_tr = proto_rect(500, 1200, 1500, 1700);
        let u_bl = u_region(-1500, 0, false, false);
        let u_tr_split = u_region(500, 1200, true, true);
        let l_tr_missing = l_missing_leg(500, 1200, true);
        let ht = Mirror {
            centre: Some(0),
            level: false,
            kind: SymmetryKind::HalfTurn,
        };
        assert!(images(
            &w_bl,
            Some(&u_bl),
            "m3",
            &w_tr,
            Some(&u_tr_split),
            "m3",
            ht,
        ));
        assert!(!images(
            &w_bl,
            Some(&u_bl),
            "m3",
            &w_tr,
            Some(&l_tr_missing),
            "m3",
            ht,
        ));
    }
}
