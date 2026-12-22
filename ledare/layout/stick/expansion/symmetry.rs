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
//!
//! This file holds what the joins make of the statements' points ([`Made`]),
//! and makes each statement's correspondence of it
//! ([`Expander::correspond`]). The rest is by its question:
//!
//! - [`images`]: when are two contacts each other's images?
//! - [`sites`]: which contacts are placed on a band, and which are exported?
//! - [`cell_pins`] and, over a whole statement, [`cell_matches`]: which pins of
//!   two rows of cells pair, and which have no image?
//! - [`pairs`]: which nodes, heads and pins does a statement pair?
//! - [`centre`] and [`about_track`]: where is its centre, or the axis height
//!   that its `about` track gives?
//! - [`fill`]: what does it ask of its frame's fill?
//! - [`image_gaps`], [`image_heights`] and [`centroids`]: which gaps does it
//!   hold equal, and what do the placed rows contradict?

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::Rect;
use expansion_rust_proto::ledare::stick::CellPinPairs;
use graph_rust_proto::ledare::routing::{
    Correspondence, HeadPairs, Pair,
    correspondence::{Axis, Transform},
};
use placed_rust_proto::ledare::rows::Contact;
use stick_frontend::Span;
use stick_frontend::variant::{Id, Point, Set, Symmetry, SymmetryKind};

use super::opposing::{Link, Mapped, SiteEnd};
use super::{Expander, origin, written};
use crate::contacts::{self, window};
use crate::gaps;

#[path = "symmetry/about_track.rs"]
mod about_track;
#[path = "symmetry/cell_matches.rs"]
mod cell_matches;
#[path = "symmetry/cell_pins.rs"]
mod cell_pins;
#[path = "symmetry/centre.rs"]
mod centre;
#[path = "symmetry/centroids.rs"]
mod centroids;
#[path = "symmetry/fill.rs"]
mod fill;
#[path = "symmetry/image_gaps.rs"]
mod image_gaps;
#[path = "symmetry/image_heights.rs"]
mod image_heights;
#[path = "symmetry/images.rs"]
mod images;
#[path = "symmetry/pairs.rs"]
mod pairs;
#[path = "symmetry/sites.rs"]
mod sites;

use fill::marks_fill;
pub(super) use fill::top_to_bottom;
use images::{Mirror, contact_region};
use pairs::{Missed, Paired};
use sites::SymmetrySiteTable;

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

impl<'a> Expander<'a> {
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

    /// Each statement's correspondence, in the order of the text.
    pub(super) fn correspond(&mut self, site_table: &SymmetrySiteTable<'a>) {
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
                self.over_images(s, centre, site_table);
                let Paired {
                    pairs,
                    heads,
                    cell_pins,
                    links,
                    missed,
                } = self.pairs(s, centre, &name, site_table);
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
                let found = self.about(s, &name, site_table).or_else(|| {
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

    /// Checks that each pair of columns under `s` whose `centred_on` can't be judged
    /// syntactically by `resolve` — either under a `half_turn` with a written
    /// `about` (whose centre may stand off the frame's axis) when one stands
    /// over a part or pin-filtered set, or under any symmetry when one narrows
    /// `centred_on` with `only`/`without` — stands over contacts at each other's
    /// mirror places, as many as each other, as the rows place them: refused
    /// at the image's `centred_on` otherwise (stick_format.md, "Symmetry").
    fn over_images(
        &mut self,
        s: &Symmetry,
        centre: Option<i64>,
        site_table: &SymmetrySiteTable<'a>,
    ) {
        let variant = self.variant;
        for &(a, b) in &s.columns {
            let (x, y) = (&variant.column(a).centred_on, &variant.column(b).centred_on);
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
            let images = found
                .is_some_and(|(p, q)| site_table.contacts_have_bijective_images(&p, &q, mirror));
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
                         their `centred_on` names don't stand at each other's mirror places as the rows \
                         place them",
                        variant.name(a),
                        variant.name(b)
                    ),
                );
            }
        }
    }

    /// Refuses each statement that pairs no node and would hold nothing
    /// ([`idle`]), unless it lists a row of cells' pin without an image,
    /// from its sets or from `interface(...)` ([`Self::unpaired_exported`]),
    /// which shows it: so this runs once both have listed theirs.
    pub(super) fn refuse_idle(&mut self) {
        for (name, range, said) in std::mem::take(&mut self.idle) {
            if !self.unpaired.iter().any(|u| u.statement == name) {
                self.fail(range, said);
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
}

#[cfg(test)]
#[path = "symmetry_tests.rs"]
mod tests;
