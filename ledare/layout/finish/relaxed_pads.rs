// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! G13's end pads at cuts: the rounds that draw them (the old relaxed_rules.py's
//! `end_pads`, with `_contested_pads`, `_match_fills`, `_symmetric` and
//! `_signature`), their finishing on the finished geometry
//! (`_withdrawn_notches`, `_tied_pads`, `_still_ends`), the mirror groups
//! that they share with the end caps (`mirror_groups`), and G13's check of
//! the finished cell's relaxed enclosures (`enclosure_findings`).
//! The old relaxed_rules.py called these through ledare.layout._core
//! (proposals/done/layout_in_rust.md, step 4; decisions/layout_library.md, "A
//! finished cell draws G13's wider metal lines ...").
//!
//! Each answer is the old relaxed_rules.py's on the same shapes, its words and its
//! order. A shape is the room's `Kept`, which compares as Python's `Shape`
//! does, its source and scope aside; a cut and a line carry their scope
//! (`Scoped`), which a statement reads. The landings at a cut come from the
//! caller (`Candidates`): the crate `relaxed_fill`'s reading, or the
//! caller's own, as a test's.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::convert::Infallible;

use geometry::Rect;
use joined::Joined;
use meeting::spanned;
#[cfg(test)]
use relaxed_fill::pad_blocker;
use relaxed_fill::{
    COVERED, Drawn, Reading, draws_end, end_pad_reach, end_pad_window, has_end, landings_in_layers,
    notch_fill, notched_with_space, on_pin, same_near,
};
use relaxed_room::{
    Explained, Failure, Kept, Metal, Near, PLATE_SPACE, Room, WIDE_STUB_SPACE, narrow_corner,
    near_plate, near_wide_stub, pair_wide_stub, plate_breaks, reach, wide_stub_breaks,
};
use relaxed_widths::{Axis, mirror, mirror_axes};
use statements::{Relaxation, Relaxed};
use tech::Tech;

pub const ON_PIN: &str = "its net's pin, the metal that a parent lands on";
pub const IMAGE_PAD_BLOCKED: &str = "its mirror image's pad has no room";
pub const CONTESTED_PAD: &str =
    "a neighbouring cut's pad wants the same room, and neither takes it";
pub const NO_IMAGE_PAD: &str = "its net's mirror image has no cut padded alike";
pub const AMBIGUOUS_IMAGE: &str = "its mirror images aren't closed under the cell's mirrors";
pub const IMAGE_STATED: &str = "its mirror image keeps no pad by a statement";
pub const PARTNER_FILL_STATED: &str = "the pad that its fill joins keeps no fill by a statement";
pub const NOTCH: &str = "same-net notch spacing";
pub const WITH_PAD: &str = " with a neighbouring pad";
pub const UNCOVERED_NOTCH: &str = "same-net notch spacing, where a pad that a later reading \
                                   withdrew covered the gap when this one or a pad tied to it \
                                   was judged";
pub const STATED_FILL: &str = "no_notch_fill";
pub const IMAGE_FILL: &str = "its mirror image's pad isn't filled alike";
pub const MATCHED_FILL: &str = "its matched group's pads aren't filled alike";
pub const MATCHED_PAD: &str = "its matched group's pads aren't drawn alike";
pub const CHECKED_SITE: &str = "checked child access site boundary";
const CORNER_NECK: &str = "same-net corner neck";
const SPACING: &str = "metal or cut spacing, or abutment";

/// Whether `shape` (a candidate pad or notch fill) at `cut` exits the exact
/// rectilinear region of any nonrectangular checked child access site that
/// `cut` lands on.
///
/// Rectangular sites retain standard G13 relaxed enclosures (required
/// pre-finishing pad containment is enforced during lowering and external
/// wiring). Nonrectangular sites matching `(shape.layer, shape.net)` whose
/// exact region contains `cut.rect` constrain `shape` so finishing metal never
/// spills outside the exact region or into a notch/cavity.
pub fn checked_site_blocks(room: &Room, cut: &Kept, shape: &Kept) -> bool {
    if room.checked_sites.is_empty() {
        return false;
    }
    let mut landed = false;
    for site in &room.checked_sites {
        if site.region.single_rect().is_none()
            && site.layer == shape.layer
            && site.net == shape.net
            && site.region.contains_rect(&cut.rect)
        {
            landed = true;
            if site.region.contains_rect(&shape.rect) {
                return false;
            }
        }
    }
    landed
}

/// A shape as given, with the path of the drawing that drew it, "" for
/// the cell's own (Python's `Shape.scope`), its source (`Shape.source`),
/// and whether the cell itself drew it (`own`: false for a placed block's,
/// a subcell's, or a `pass_through` copy's shape), which its equality leaves
/// out: a caller's own reading of the landings reads them, and they come
/// back as given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scoped {
    pub shape: Kept,
    pub scope: String,
    pub source: i32,
    pub own: bool,
}

impl Scoped {
    /// A shape that the rounds make, a fill or a reading's own, of no
    /// drawing and no source, as Python's `Shape(...)` made it.
    pub fn made(shape: Kept) -> Scoped {
        Scoped {
            shape,
            scope: String::new(),
            source: 0,
            own: true,
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The pairs that `Judge::pairs` gave on this thread, which the tests
    /// count.
    pub(crate) static PAIRS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The lookups of a net among a matched member's (`member_holds`) on
    /// this thread, which the tests count.
    pub(crate) static PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The entries that the landing index inspected on this thread, and of
    /// each reading of the landings that `Landings` made, those that it
    /// inspected, which the tests bound one by one.
    pub(crate) static LANDING_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static EACH_READING: std::cell::RefCell<Vec<usize>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// The steps that building and keeping the components took on this
    /// thread: the sweep's steps, each pair of boxes that it found and each
    /// shape that a build took, and each shape compared with one added
    /// after, which the tests count.
    pub(crate) static JOINS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The lookups of a matched group's net's pads on a layer that
    /// `tied_pads` made on this thread, which the tests count.
    pub(crate) static TIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether `nets`, a matched member's, hold `net`: one lookup of a set,
/// however many nets the member has (commit 3005a3253).
fn member_holds(nets: &HashSet<String>, net: &str) -> bool {
    #[cfg(test)]
    PROBES.with(|probes| probes.set(probes.get() + 1));
    nets.contains(net)
}

/// One end's outcome (the old relaxed_rules.py's `EndPad`): the cut, by its place
/// among those given, its line, its pad or None, why none, and the fill
/// drawn with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndPad {
    pub cut: usize,
    pub line: Scoped,
    pub pad: Option<Scoped>,
    pub why: String,
    pub fills: Vec<Kept>,
}

/// Why the rounds stopped: the room's error, the notch sites', or the
/// caller's, its landings' reading's.
#[derive(Debug)]
pub enum Stop<E> {
    Room(Failure),
    Notches(connectivity::Refusal<Infallible>),
    Caller(E),
}

impl<E> From<Failure> for Stop<E> {
    fn from(failure: Failure) -> Stop<E> {
        Stop::Room(failure)
    }
}

impl<E> From<tech::Error> for Stop<E> {
    fn from(error: tech::Error) -> Stop<E> {
        Stop::Room(Failure::Tech(error))
    }
}

/// The reading of the landings at a cut, the end pads' or the relaxed
/// enclosures' (the old relaxed_rules.py's `candidates`): each line and its pad,
/// each with its drawing and source, at the cut, the given one by its
/// place, among the shapes of its net, each with its own.
pub trait Candidates<E> {
    fn read(
        &mut self,
        tech: &Tech,
        cut: usize,
        at: &Scoped,
        shapes: &NetShapes,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<E>>;
}

/// The shapes of one net among which the rounds read the landings at each
/// of its cuts, in the order in which they came: all of them, as a
/// caller's own reading takes them, and, for the crate `relaxed_fill`'s
/// reading (`Landings`, `relaxed_fill::NetMetal`), an index of them by
/// conductor and grid square (the room's `Near`), and the components that
/// a conductor's touching shapes make, edges and corners included, for the
/// conductors that an end-pad reading asks for, built at its first ask of
/// the sweep's pairs (`meeting`) and kept as shapes are added
/// (`Components`). A cut's reading takes the shapes about it, or the
/// components at it, of its landing conductors alone: a capacitor's net
/// holds its thousands of cuts, which no cut's landings are among (commit 2d208e41a),
/// and a net's thousands of vias stand on as many shapes of their own
/// (commit 3005a3253). The index files each shape by its span normalized
/// (`spanned`), and counts what it inspects (`about`), which the tests
/// hold.
#[derive(Debug, Default)]
pub struct NetShapes {
    all: Vec<Scoped>,
    by_layer: HashMap<String, Vec<usize>>,
    near: Near,
    /// Spatial index of the cell's own shapes alone (`s.own == true`), with
    /// each entry's index in `all`, so foreign-cut ownership checks inspect no
    /// child shapes.
    own_near: Near,
    own_places: Vec<usize>,
    own_layers: HashSet<String>,
    components: RefCell<HashMap<String, Components>>,
}

/// Whether two rectangles touch, edges and corners included.
fn touching(a: &Rect, b: &Rect) -> bool {
    a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
}

/// The places that `near` files on `layer` about `rect`, by its span
/// normalized, counted as the index inspected them (`LANDING_READS`): the
/// work of finding them, which the tests hold.
fn about(near: &Near, layer: &str, rect: &Rect) -> Vec<usize> {
    let (places, _inspected) = near.inspected(&[layer], &spanned(rect), 0);
    #[cfg(test)]
    LANDING_READS.with(|reads| reads.set(reads.get() + _inspected));
    places
}

/// The components of one conductor's shapes of a net, by their places: a
/// union-find, each root's places held, the smaller's moved to the
/// larger's root as two join, so that a root is a few links from each.
#[derive(Debug, Default)]
struct Components {
    parent: HashMap<usize, usize>,
    members: HashMap<usize, Vec<usize>>,
    has_own: HashMap<usize, bool>,
}

/// Counts `steps` of the components' work (`JOINS`).
fn joined(_steps: usize) {
    #[cfg(test)]
    JOINS.with(|joins| joins.set(joins.get() + _steps));
}

impl Components {
    /// The components of the shapes at `places`, each read by its own
    /// rectangle: the pairs of them that touch, found by the sweep
    /// (`meeting`) over their spans normalized, edges included, and joined
    /// where the touch predicate, which reads the originals, joins them.
    /// Identical rectangles are one box to the sweep, so that coincident
    /// shapes give it one box and one pair, not every pair of them, where
    /// adding each to the index compared it with every one added before
    /// (commit 6ccc798ba): a box that touches itself joins its shapes, and
    /// one that touches another joins its shapes and the other's, as each
    /// shape of either touches each of the other's.
    fn built(places: &[usize], all: &[Scoped]) -> Components {
        let mut components = Components::default();
        let mut boxes: Vec<Rect> = Vec::new();
        let mut members: Vec<Vec<usize>> = Vec::new();
        let mut classes: HashMap<Rect, usize> = HashMap::new();
        for &place in places {
            components.parent.insert(place, place);
            components.members.insert(place, vec![place]);
            components.has_own.insert(place, all[place].own);
            let rect = all[place].shape.rect;
            let class = *classes.entry(rect).or_insert_with(|| {
                boxes.push(rect);
                members.push(Vec::new());
                boxes.len() - 1
            });
            members[class].push(place);
        }
        let spans: Vec<Rect> = boxes.iter().map(spanned).collect();
        let mut gathered = vec![false; boxes.len()];
        for (class, rect) in boxes.iter().enumerate() {
            if touching(rect, rect) {
                components.gather(&members, &mut gathered, class);
            }
        }
        // Each pair joined as the sweep finds it, none held (commit 6ccc798ba's
        // re-check).
        let steps = meeting::each(&spans, &spans, 0, |i, j| {
            if i < j && touching(&boxes[i], &boxes[j]) {
                components.gather(&members, &mut gathered, i);
                components.gather(&members, &mut gathered, j);
                components.join(members[i][0], members[j][0]);
            }
        });
        joined(steps + places.len());
        components
    }

    /// Joins the shapes of the box `class`, once.
    fn gather(&mut self, members: &[Vec<usize>], gathered: &mut [bool], class: usize) {
        if !std::mem::replace(&mut gathered[class], true) {
            for &place in &members[class][1..] {
                self.join(members[class][0], place);
            }
        }
    }

    /// Adds `place`, of `layer`, joined to each shape already added that
    /// touches it, which `near` holds among the net's. Returns whether `place`
    /// merged two or more previously distinct components.
    fn add(&mut self, place: usize, layer: &str, all: &[Scoped], near: &Near) -> bool {
        self.parent.insert(place, place);
        self.members.insert(place, vec![place]);
        self.has_own.insert(place, all[place].own);
        let rect = &all[place].shape.rect;
        let mut first_root: Option<usize> = None;
        let mut merged = false;
        for other in near.indices(&[layer], &spanned(rect), 0) {
            joined(1);
            if other != place
                && self.parent.contains_key(&other)
                && touching(&all[other].shape.rect, rect)
            {
                let root = self.root(other);
                match first_root {
                    None => first_root = Some(root),
                    Some(prev) if prev != root => merged = true,
                    Some(_) => {}
                }
                self.join(place, other);
            }
        }
        merged
    }

    /// The root of `place`'s component.
    fn root(&self, mut place: usize) -> usize {
        while let Some(&parent) = self.parent.get(&place) {
            if parent == place {
                break;
            }
            place = parent;
        }
        place
    }

    fn join(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.root(a), self.root(b));
        if ra == rb {
            return;
        }
        let size = |root: usize| self.members.get(&root).map_or(0, Vec::len);
        let (keep, gone) = if size(ra) >= size(rb) {
            (ra, rb)
        } else {
            (rb, ra)
        };
        self.parent.insert(gone, keep);
        let moved = self.members.remove(&gone).unwrap_or_default();
        self.members.entry(keep).or_default().extend(moved);
        if self.has_own.remove(&gone).unwrap_or(false) {
            self.has_own.insert(keep, true);
        }
    }
}

impl NetShapes {
    fn push(&mut self, shape: Scoped) {
        let _ = self.push_checking_merge(shape, false);
    }

    /// Pushes `shape` onto the net's shapes and updates any maintained
    /// components on its layer. When `track_merge` is true, ensures the
    /// layer's components are built and, if `shape` bridged two or more
    /// previously separate components, returns the rectangles of the merged
    /// component so callers can reschedule enrolled cuts on it.
    fn push_checking_merge(&mut self, shape: Scoped, track_merge: bool) -> Option<Vec<Rect>> {
        let place = self.all.len();
        let layer = shape.shape.layer.clone();
        if track_merge && !self.components.get_mut().contains_key(&layer) {
            let built = {
                let places = self.by_layer.get(&layer).map_or(&[][..], Vec::as_slice);
                Components::built(places, &self.all)
            };
            self.components.get_mut().insert(layer.clone(), built);
        }
        self.near.add(Kept {
            rect: spanned(&shape.shape.rect),
            ..shape.shape.clone()
        });
        if shape.own {
            self.own_near.add(Kept {
                rect: spanned(&shape.shape.rect),
                ..shape.shape.clone()
            });
            self.own_places.push(place);
            self.own_layers.insert(layer.clone());
        }
        self.by_layer.entry(layer.clone()).or_default().push(place);
        self.all.push(shape);
        // A conductor whose components a reading asked for keeps them.
        if let Some(components) = self.components.get_mut().get_mut(&layer) {
            let merged = components.add(place, &layer, &self.all, &self.near);
            if track_merge && merged {
                let root = components.root(place);
                return Some(
                    components.members[&root]
                        .iter()
                        .map(|&member| self.all[member].shape.rect)
                        .collect(),
                );
            }
        }
        None
    }

    /// All of them, in their order.
    pub fn all(&self) -> &[Scoped] {
        &self.all
    }

    fn has_own_on_layer(&self, layer: &str) -> bool {
        self.own_layers.contains(layer)
    }

    /// Whether any connected component of `layer` overlapping `cut` contains
    /// at least one `own == true` shape (even if that own shape lies outside
    /// `end_pad_reach`, e.g., a remote bridge joining two foreign pieces).
    fn own_in_component_at(&self, layer: &str, cut: &Rect) -> bool {
        if !self.has_own_on_layer(layer) {
            return false;
        }
        let mut built = self.components.borrow_mut();
        let components = built.entry(layer.to_string()).or_insert_with(|| {
            let places = self.by_layer.get(layer).map_or(&[][..], Vec::as_slice);
            Components::built(places, &self.all)
        });
        for place in about(&self.near, layer, cut) {
            let r = &self.all[place].shape.rect;
            if r.x0 < cut.x1 && cut.x0 < r.x1 && r.y0 < cut.y1 && cut.y0 < r.y1 {
                let root = components.root(place);
                if components.has_own.get(&root).copied().unwrap_or(false) {
                    return true;
                }
            }
        }
        false
    }

    /// All foreign (`own == false`) rectangles of `layer` belonging to the
    /// assembled connected component(s) overlapping `cut`, so callers can
    /// compare the foreign-only reading against the assembled reading.
    fn foreign_in_component_at(&self, layer: &str, cut: &Rect) -> Vec<Rect> {
        let mut built = self.components.borrow_mut();
        let components = built.entry(layer.to_string()).or_insert_with(|| {
            let places = self.by_layer.get(layer).map_or(&[][..], Vec::as_slice);
            Components::built(places, &self.all)
        });
        let mut roots: Vec<usize> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        for place in about(&self.near, layer, cut) {
            let r = &self.all[place].shape.rect;
            if r.x0 < cut.x1 && cut.x0 < r.x1 && r.y0 < cut.y1 && cut.y0 < r.y1 {
                let root = components.root(place);
                if seen.insert(root) {
                    roots.push(root);
                }
            }
        }
        let mut foreign = Vec::new();
        for root in roots {
            for &place in &components.members[&root] {
                if !self.all[place].own {
                    foreign.push(self.all[place].shape.rect);
                }
            }
        }
        foreign
    }
}

impl relaxed_fill::NetMetal for NetShapes {
    fn any(&self, layer: &str) -> bool {
        self.by_layer
            .get(layer)
            .is_some_and(|places| !places.is_empty())
    }

    fn near(&self, layer: &str, near: &Rect) -> Vec<Rect> {
        about(&self.near, layer, near)
            .into_iter()
            .map(|place| self.all[place].shape.rect)
            .collect()
    }

    fn components_at(&self, layer: &str, cut: &Rect) -> Vec<Vec<Rect>> {
        let mut built = self.components.borrow_mut();
        let components = built.entry(layer.to_string()).or_insert_with(|| {
            let places = self.by_layer.get(layer).map_or(&[][..], Vec::as_slice);
            Components::built(places, &self.all)
        });
        // The components of the shapes over the cut, each once, in the
        // order of the first of them over it, as `landing_components`
        // seeds them.
        let mut roots: Vec<usize> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        for place in about(&self.near, layer, cut) {
            let r = &self.all[place].shape.rect;
            if r.x0 < cut.x1 && cut.x0 < r.x1 && r.y0 < cut.y1 && cut.y0 < r.y1 {
                let root = components.root(place);
                if seen.insert(root) {
                    roots.push(root);
                }
            }
        }
        roots
            .iter()
            .map(|root| {
                components.members[root]
                    .iter()
                    .map(|&place| self.all[place].shape.rect)
                    .collect()
            })
            .collect()
    }
}

/// Each net's shapes (`NetShapes`), as the rounds draw pads and fills.
#[derive(Default)]
struct Nets {
    nets: HashMap<String, NetShapes>,
    none: NetShapes,
}

impl Nets {
    fn of<'a>(shapes: impl IntoIterator<Item = &'a Scoped>) -> Nets {
        let mut nets = Nets::default();
        for shape in shapes {
            nets.push(shape.clone());
        }
        nets
    }

    fn push(&mut self, shape: Scoped) {
        self.nets
            .entry(shape.shape.net.clone())
            .or_default()
            .push(shape);
    }

    fn push_checking_merge(&mut self, shape: Scoped, track_merge: bool) -> Option<Vec<Rect>> {
        self.nets
            .entry(shape.shape.net.clone())
            .or_default()
            .push_checking_merge(shape, track_merge)
    }

    fn get(&self, net: &str) -> &NetShapes {
        self.nets.get(net).unwrap_or(&self.none)
    }
}

/// The crate `relaxed_fill`'s reading of the landings at a cut, as data
/// (the old relaxed_rules.py's `Landings`): `reading`'s, where a drawing in `drawn`
/// draws a landing as `directed` says (`relaxed_fill::landings`), among the
/// shapes of the cut's net on the conductors where it reads them, which it
/// takes by their index, and none where it reads no conductor at the cut.
/// Each line carries the path of the drawing that draws it, a pad none.
pub struct Landings<'a> {
    pub reading: Reading,
    pub drawn: &'a Drawn,
    pub directed: bool,
}

/// Whether the cell's own metal (`own == true`) stands within the reading's
/// reach of `cut` on `layer`, rejecting ineligible conductors before reading
/// their components or shapes.
fn own_near_cut(shapes: &NetShapes, reading: Reading, layer: &str, cut: &Rect) -> bool {
    let reach = match reading {
        Reading::EndPads => end_pad_reach(cut),
        Reading::Enclosures => 0,
    };
    shapes
        .own_near
        .indices(&[layer], &spanned(cut), reach)
        .into_iter()
        .any(|k| {
            let r = &shapes.all[shapes.own_places[k]].shape.rect;
            match reading {
                Reading::EndPads => {
                    i128::from(r.x0) <= i128::from(cut.x1) + reach
                        && i128::from(cut.x0) <= i128::from(r.x1) + reach
                        && i128::from(r.y0) <= i128::from(cut.y1) + reach
                        && i128::from(cut.y0) <= i128::from(r.y1) + reach
                }
                Reading::Enclosures => r.overlaps(cut),
            }
        })
}

/// Whether the cell's own metal (`own == true`) draws the landing of `reading`
/// on `layer` at `cut` (`line`): standing at `line`'s far station for end pads
/// (`draws_end`), or overlapping `cut` for relaxed enclosures.
fn own_draws(shapes: &NetShapes, reading: Reading, layer: &str, line: &Rect, cut: &Rect) -> bool {
    let about = match reading {
        Reading::EndPads => line,
        Reading::Enclosures => cut,
    };
    shapes
        .own_near
        .indices(&[layer], &spanned(about), 0)
        .into_iter()
        .any(|k| {
            let s = &shapes.all[shapes.own_places[k]];
            match reading {
                Reading::EndPads => draws_end(&s.shape.rect, line, cut),
                Reading::Enclosures => s.shape.rect.overlaps(cut),
            }
        })
}

impl<E> Candidates<E> for Landings<'_> {
    fn read(
        &mut self,
        tech: &Tech,
        _cut: usize,
        at: &Scoped,
        shapes: &NetShapes,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<E>> {
        #[cfg(test)]
        let before = LANDING_READS.with(std::cell::Cell::get);
        let found = landings_in_layers(
            tech,
            self.reading,
            self.drawn,
            self.directed,
            at.shape.metal(),
            shapes,
            |layer| {
                at.own
                    || (shapes.has_own_on_layer(layer)
                        && (own_near_cut(shapes, self.reading, layer, &at.shape.rect)
                            || (self.reading == Reading::EndPads
                                && shapes.own_in_component_at(layer, &at.shape.rect))))
            },
        )?;
        #[cfg(test)]
        EACH_READING.with(|each| {
            let inspected = LANDING_READS.with(std::cell::Cell::get) - before;
            each.borrow_mut().push(inspected);
        });
        let net = &at.shape.net;
        let mut foreign_by_layer: HashMap<String, Vec<Rect>> = HashMap::new();
        let mut kept_landings = Vec::new();
        for (layer, line, pad, scope) in found {
            let owned = if at.own || own_draws(shapes, self.reading, &layer, &line, &at.shape.rect)
            {
                true
            } else if self.reading == Reading::EndPads {
                // If the parent's own metal bridged or extended foreign pieces
                // to create an end that the foreign-only geometry did not have
                // (even without covering the far station itself), the parent
                // must judge that newly created end.
                let foreign = foreign_by_layer
                    .entry(layer.clone())
                    .or_insert_with(|| shapes.foreign_in_component_at(&layer, &at.shape.rect));
                !has_end(
                    tech,
                    &at.shape.layer,
                    &at.shape.rect,
                    &layer,
                    foreign,
                    line.height() > line.width(),
                )?
            } else {
                false
            };
            if !owned {
                continue;
            }
            let kept = |rect: Rect| Kept {
                layer: layer.clone(),
                rect,
                net: net.clone(),
                relaxed_strip: false,
            };
            let line_own = scope.is_empty();
            kept_landings.push((
                Scoped {
                    shape: kept(line),
                    scope,
                    source: 0,
                    own: line_own,
                },
                Scoped::made(kept(pad)),
            ));
        }
        Ok(kept_landings)
    }
}

/// What the rounds read beside the cuts and the room (`end_pads`'
/// keywords): the nets' mirror images, the matched groups, each a list of
/// its members' nets, each a set, the statements, and the options.
pub struct Options<'a> {
    pub images: &'a HashMap<String, String>,
    pub matched_groups: &'a [Vec<HashSet<String>>],
    pub no_end_pads: &'a [Relaxation],
    pub no_notch_fill: &'a [Relaxation],
    pub stated_why: &'a str,
    pub keep_pins: bool,
    pub match_pads: bool,
    pub cut_vias: Option<&'a HashMap<(String, Rect), String>>,
}

/// `_shape_key`'s order of two shapes: layer, rectangle, net, the one
/// copy's (`joined::key_order`), which the end caps share.
pub fn key_order(a: &Kept, b: &Kept) -> Ordering {
    joined::key_order((&a.layer, &a.rect, &a.net), (&b.layer, &b.rect, &b.net))
}

/// Whether `line`'s layer runs vertically, its height over its width.
fn vertical(line: &Kept) -> bool {
    let (w, h) = line.rect.spans();
    h > w
}

/// Whether `statement` covers the end of `line` at `cut`
/// (the old relaxed_rules.py's `covers`): by the line's net and layer, and, where
/// it names vias (`NoEndPads.at`), by the via that drew the cut, which
/// `cut_vias` gives by the cut's layer and rectangle; never at a cut that
/// another drawing drew, nor for a line that the cell doesn't draw, by the
/// scope that each carries.
pub fn covers(
    statement: &Relaxation,
    line: &Scoped,
    cut: Option<&Scoped>,
    cut_vias: Option<&HashMap<(String, Rect), String>>,
) -> bool {
    if cut.is_some_and(|c| !c.scope.is_empty()) || !line.scope.is_empty() {
        return false;
    }
    let at: &[String] = if statement.kind == Relaxed::NoEndPads {
        &statement.at
    } else {
        &[]
    };
    let line = &line.shape;
    (statement.nets.is_empty() || statement.nets.contains(&line.net))
        && (statement.layers.is_empty() || statement.layers.contains(&line.layer))
        && (at.is_empty()
            || cut.is_some_and(|c| {
                cut_vias
                    .and_then(|vias| vias.get(&(c.shape.layer.clone(), c.shape.rect)))
                    .is_some_and(|via| at.contains(via))
            }))
}

/// Whether one of `statements` covers `line` at `cut`.
fn stated(
    statements: &[Relaxation],
    line: &Scoped,
    cut: &Scoped,
    cut_vias: Option<&HashMap<(String, Rect), String>>,
) -> bool {
    statements
        .iter()
        .any(|s| covers(s, line, Some(cut), cut_vias))
}

/// A mirror: its axis and its centre.
pub type Mirror = (Axis, i64);

/// The mirror axes about which pads and caps take their mirror images
/// (the old relaxed_rules.py's `_stated_axes`): none where the nets have none.
pub fn stated_axes(bbox: &Rect, images: &HashMap<String, String>) -> Vec<Mirror> {
    if images.is_empty() {
        Vec::new()
    } else {
        mirror_axes(bbox).to_vec()
    }
}

/// Candidates, by number, that mirroring joins (the old relaxed_rules.py's
/// `_MirrorGroup`): the mirrors that map one onto another, in order, and
/// whether every member's image under each of them is a member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorGroup {
    pub numbers: Vec<usize>,
    pub axes: Vec<Mirror>,
    pub closed: bool,
}

/// The least member of `number`'s set, every member on its path made to
/// point at it: the least, as each union points the greater root at the
/// lesser, whatever path it takes.
fn root(parent: &mut [usize], number: usize) -> usize {
    let mut found = number;
    while parent[found] != found {
        found = parent[found];
    }
    let mut at = number;
    while parent[at] != found {
        let next = parent[at];
        parent[at] = found;
        at = next;
    }
    found
}

/// The candidates, by number, in the groups that mirroring joins
/// (the old relaxed_rules.py's `_mirror_groups`): each with every other whose key
/// is one of its images under a mirror (`images`, each with its mirror),
/// and with theirs, each group in order, in the order of its first member.
pub fn mirror_groups<K: std::hash::Hash + Eq>(
    keys: &[K],
    images: &[Vec<(Mirror, K)>],
) -> Vec<MirrorGroup> {
    let mut at: HashMap<&K, Vec<usize>> = HashMap::new();
    for (number, key) in keys.iter().enumerate() {
        at.entry(key).or_default().push(number);
    }
    let mut parent: Vec<usize> = (0..keys.len()).collect();
    for (number, mirrors) in images.iter().enumerate() {
        for (_, image) in mirrors {
            for &other in at.get(image).map_or(&[][..], Vec::as_slice) {
                if other != number {
                    let (a, b) = (root(&mut parent, number), root(&mut parent, other));
                    let (low, high) = if a <= b { (a, b) } else { (b, a) };
                    parent[high] = low;
                }
            }
        }
    }
    let mut joined: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for number in 0..keys.len() {
        let r = root(&mut parent, number);
        joined.entry(r).or_default().push(number);
    }
    // Each group's root is its least member, so the map's order is that of
    // the groups' first members.
    joined
        .into_values()
        .map(|numbers| {
            let members: HashSet<usize> = numbers.iter().copied().collect();
            let images_at = |image: &K| at.get(image).map_or(&[][..], Vec::as_slice);
            let mut axes: BTreeSet<Mirror> = BTreeSet::new();
            for &number in &numbers {
                for (axis, image) in &images[number] {
                    if images_at(image)
                        .iter()
                        .any(|o| *o != number && members.contains(o))
                    {
                        axes.insert(*axis);
                    }
                }
            }
            let closed = numbers.iter().all(|&number| {
                images[number]
                    .iter()
                    .filter(|(axis, _)| axes.contains(axis))
                    .all(|(_, image)| images_at(image).iter().any(|o| members.contains(o)))
            });
            MirrorGroup {
                numbers,
                axes: axes.into_iter().collect(),
                closed,
            }
        })
        .collect()
}

/// Whether `fills` are their own mirror image about each of the axes
/// (the old relaxed_rules.py's `_symmetric`).
fn symmetric(fills: &[Kept], axes: &[Mirror]) -> Result<bool, Failure> {
    let rects: HashSet<(&str, Rect)> = fills.iter().map(|f| (f.layer.as_str(), f.rect)).collect();
    for (axis, center) in axes {
        for (layer, rect) in &rects {
            if !rects.contains(&(*layer, mirror(rect, *axis, *center)?)) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// A pad's fill as it stands about the pad, the same for every pad filled
/// alike, whether moved or mirrored (the old relaxed_rules.py's `_signature`).
type Signature = (String, i128, i128, Vec<Vec<(i128, i128)>>);

fn signature(pad: &Kept, fills: &[Kept]) -> Signature {
    let r = &pad.rect;
    let (cx, cy) = (
        i128::from(r.x0) + i128::from(r.x1),
        i128::from(r.y0) + i128::from(r.y1),
    );
    let view = |sx: i128, sy: i128| -> Vec<Vec<(i128, i128)>> {
        let mut found: Vec<Vec<(i128, i128)>> = fills
            .iter()
            .map(|f| {
                let mut corners: Vec<(i128, i128)> = Vec::with_capacity(4);
                for x in [f.rect.x0, f.rect.x1] {
                    for y in [f.rect.y0, f.rect.y1] {
                        corners
                            .push((sx * (2 * i128::from(x) - cx), sy * (2 * i128::from(y) - cy)));
                    }
                }
                corners.sort_unstable();
                corners
            })
            .collect();
        found.sort();
        found
    };
    let least = [(1, 1), (-1, 1), (1, -1), (-1, -1)]
        .into_iter()
        .map(|(sx, sy)| view(sx, sy))
        .min()
        .expect("four views");
    let (w, h) = r.spans();
    (pad.layer.clone(), w, h, least)
}

/// One pad, or a group of mirrored pads, with room among what is drawn so
/// far (the old relaxed_rules.py's `_Proposal`): each member's cut, by its place,
/// the cut, its line, its pad and why it isn't drawn ("" or `COVERED`), the
/// fill that closes its notches, the mirrors that map the group, the
/// cluster that its fill joins it to, and its members that go without by a
/// partner's statement alone.
struct Proposal {
    members: Vec<(usize, Scoped, Scoped, Scoped, String)>,
    fills: Vec<Kept>,
    axes: Vec<Mirror>,
    cluster: Option<usize>,
    partnered: BTreeSet<usize>,
}

impl Proposal {
    /// The pads that it draws, as given.
    fn pads(&self) -> Vec<Scoped> {
        self.members
            .iter()
            .filter(|(.., why)| why.is_empty())
            .map(|(_, _, _, pad, _)| pad.clone())
            .collect()
    }

    /// The pads that it draws, as the room reads them.
    fn drawn(&self) -> Vec<Kept> {
        self.pads().into_iter().map(|pad| pad.shape).collect()
    }
}

/// An index of `shapes` alone, as the old relaxed_rules.py's `_Near(shapes)`.
fn index_of<'k>(shapes: impl IntoIterator<Item = &'k Kept>) -> Near {
    let mut near = Near::new();
    for shape in shapes {
        near.add(shape.clone());
    }
    near
}

/// An index holding only MOSFET marker shapes from `shapes`; empty when `tech`
/// declares no MOSFET markers.
fn markers_index<'k>(tech: &Tech, shapes: impl IntoIterator<Item = &'k Kept>) -> Near {
    let mut near = Near::new();
    if tech.mos_markers().is_empty() {
        return near;
    }
    for shape in shapes {
        if tech.is_mos_marker(&shape.layer) {
            near.add(shape.clone());
        }
    }
    near
}

/// The conductors' pieces of `shapes`, as the old relaxed_rules.py's `_Joined`.
fn joined_of<'k>(tech: &Tech, shapes: impl IntoIterator<Item = &'k Kept>) -> Joined {
    let mut joined = Joined::default();
    for shape in shapes {
        add_joined(tech, &mut joined, shape);
    }
    joined
}

fn add_joined(tech: &Tech, joined: &mut Joined, shape: &Kept) {
    joined.add(
        joined::Shape {
            layer: shape.layer.clone(),
            rect: shape.rect,
            net: shape.net.clone(),
            relaxed_strip: shape.relaxed_strip,
        },
        tech.is_conductor(&shape.layer),
    );
}

/// What judges the rounds' pads: the room, its rules, the index of what is
/// drawn and its pieces.
struct Judge<'a> {
    room_tech: &'a Tech,
    room: &'a Room,
}

impl Judge<'_> {
    /// Whether `a` and `b`, of one net, leave a notch between them, with
    /// the net's metal near them in `near` and in `drawn` covering it
    /// (`_contested_pads`' `notched`).
    fn notched(
        &self,
        a: &Kept,
        b: &Kept,
        near: &Near,
        drawn: Option<&Near>,
    ) -> Result<bool, Failure> {
        if a.net != b.net {
            return Ok(false);
        }
        let mut covering: Vec<Rect> = Vec::new();
        for index in std::iter::once(near).chain(drawn) {
            for i in same_near(self.room_tech, self.room, &[a.metal(), b.metal()], index)? {
                covering.push(index.shapes()[i].rect);
            }
        }
        covering.push(a.rect);
        covering.push(b.rect);
        let pair_space =
            relaxed_room::pair_layer_space(self.room_tech, &a.layer, &a.rect, &b.rect, near)?;
        notched_with_space(
            self.room_tech,
            self.room,
            a.metal(),
            b.metal(),
            &covering,
            pair_space,
        )
    }

    /// Each two shapes of different groups that may stand within a space of
    /// each other, once, with their groups' numbers, each given to `visit`
    /// as it is found, in the index's order, as Python's generator gave
    /// them, none kept (`_contested_pads`' `pairs`).
    fn pairs(
        &self,
        groups: &[Vec<Kept>],
        mut visit: impl FnMut(usize, usize, &Kept, &Kept) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        let mut index = Near::new();
        let mut owners: Vec<usize> = Vec::new();
        for (number, group) in groups.iter().enumerate() {
            for shape in group {
                index.add(shape.clone());
                owners.push(number);
            }
        }
        for (i, shape) in index.shapes().iter().enumerate() {
            let space = relaxed_room::max_layer_space(self.room_tech, &shape.layer)?;
            let distance = reach(self.room_tech, self.room, &shape.layer, space.into())?;
            for j in index.indices(&[shape.layer.as_str()], &shape.rect, distance) {
                if j > i && owners[j] != owners[i] {
                    #[cfg(test)]
                    PAIRS.with(|pairs| pairs.set(pairs.get() + 1));
                    visit(owners[i], owners[j], shape, &index.shapes()[j])?;
                }
            }
        }
        Ok(())
    }
}

/// The proposals, by number, that go without, each with why, and the fill
/// of each of the rest, which this sets (the old relaxed_rules.py's
/// `_contested_pads`).
fn contested_pads(
    judge: &Judge<'_>,
    proposals: &mut [Proposal],
    near: &Near,
    joined: &mut Joined,
    fill_stated: &dyn Fn(&Scoped, &Scoped) -> bool,
) -> Result<BTreeMap<usize, String>, Failure> {
    let (tech, room) = (judge.room_tech, judge.room);
    let mut contested: BTreeMap<usize, String> = BTreeMap::new();
    let groups: Vec<Vec<Kept>> = proposals
        .iter()
        .map(|p| {
            p.drawn()
                .into_iter()
                .chain(p.fills.iter().cloned())
                .collect()
        })
        .collect();
    let mut linked: BTreeSet<(usize, usize)> = BTreeSet::new();
    judge.pairs(&groups, |one, other, a, b| {
        if judge.notched(a, b, near, None)? {
            linked.insert((one.min(other), one.max(other)));
        }
        Ok(())
    })?;
    for &(one, other) in &linked {
        let pads: Vec<Kept> = proposals[one]
            .drawn()
            .into_iter()
            .chain(proposals[other].drawn())
            .collect();
        let (pair_fills, why) = notch_fill(tech, room, &pads, near, joined)?;
        let site_blocked = why.is_empty()
            && pair_fills.iter().any(|f| {
                proposals[one]
                    .members
                    .iter()
                    .chain(&proposals[other].members)
                    .any(|(_, cut, _, _, _)| checked_site_blocks(room, &cut.shape, f))
            });
        if !why.is_empty() || site_blocked {
            let reason = if site_blocked {
                CHECKED_SITE.to_string()
            } else {
                format!("{NOTCH}{WITH_PAD}{why}")
            };
            for number in [one, other] {
                contested.entry(number).or_insert_with(|| reason.clone());
            }
        }
    }
    let mut parent: Vec<usize> = (0..proposals.len()).collect();
    for &(one, other) in &linked {
        if !contested.contains_key(&one) && !contested.contains_key(&other) {
            let (a, b) = (root(&mut parent, one), root(&mut parent, other));
            let (low, high) = if a <= b { (a, b) } else { (b, a) };
            parent[high] = low;
        }
    }
    // The clusters, by their roots, the least member of each, in the order
    // of their first members, as Python's dict of them was.
    let mut clusters: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (number, proposal) in proposals.iter_mut().enumerate() {
        if !contested.contains_key(&number) {
            let r = root(&mut parent, number);
            clusters.entry(r).or_default().push(number);
            proposal.cluster = Some(r);
        }
    }
    for members in clusters.values() {
        if members.len() == 1 {
            continue;
        }
        let pads: Vec<Kept> = members
            .iter()
            .flat_map(|&number| proposals[number].drawn())
            .collect();
        let (fills, why) = notch_fill(tech, room, &pads, near, joined)?;
        let mut why = if why.is_empty() {
            why
        } else {
            format!("{NOTCH}{WITH_PAD}{why}")
        };
        if why.is_empty()
            && fills.iter().any(|f| {
                members.iter().any(|&number| {
                    proposals[number]
                        .members
                        .iter()
                        .any(|(_, cut, _, _, _)| checked_site_blocks(room, &cut.shape, f))
                })
            })
        {
            why = CHECKED_SITE.into();
        }
        let kept = members.iter().any(|&number| {
            proposals[number]
                .members
                .iter()
                .any(|(_, cut, line, _, _)| fill_stated(line, cut))
        });
        if why.is_empty() && !fills.is_empty() && kept {
            for &number in members {
                contested.insert(number, STATED_FILL.into());
                let partnered = proposals[number]
                    .members
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, cut, line, _, _))| {
                        (!cut.scope.is_empty() || !line.scope.is_empty()) && !fill_stated(line, cut)
                    })
                    .map(|(i, _)| i)
                    .collect();
                proposals[number].partnered = partnered;
            }
            continue;
        }
        if why.is_empty() && !fills.is_empty() {
            for &number in members {
                if !symmetric(&fills, &proposals[number].axes)? {
                    why = IMAGE_FILL.into();
                    break;
                }
            }
        }
        for &number in members {
            if why.is_empty() {
                proposals[number].fills = fills.clone();
            } else {
                contested.insert(number, why.clone());
            }
        }
    }
    let owners: Vec<&Vec<usize>> = clusters
        .values()
        .filter(|m| !m.iter().any(|n| contested.contains_key(n)))
        .collect();
    let groups: Vec<Vec<Kept>> = owners
        .iter()
        .map(|members| {
            members
                .iter()
                .flat_map(|&number| proposals[number].drawn())
                .chain(proposals[members[0]].fills.iter().cloned())
                .collect()
        })
        .collect();
    let together = index_of(groups.iter().flatten());
    judge.pairs(&groups, |one, other, a, b| {
        let alone = index_of([b]);
        let mut clash = if a.net != b.net {
            let why = relaxed_room::pair_blocker(tech, room, a.metal(), b.metal(), near)?;
            !why.is_empty() && why != PLATE_SPACE && why != WIDE_STUB_SPACE
        } else {
            narrow_corner(&a.rect, &b.rect) || judge.notched(a, b, near, Some(&together))?
        };
        // Each keeps the plate's space and wide-metal stub space alone;
        // together, the one may grow a plate or wide piece within the other's.
        clash = clash
            || near_plate(tech, room, &a.layer, &[a.rect], &alone)?
            || pair_wide_stub(tech, room, a.metal(), b.metal(), near)?;
        if clash {
            for &number in owners[one].iter().chain(owners[other].iter()) {
                contested
                    .entry(number)
                    .or_insert_with(|| CONTESTED_PAD.into());
            }
        }
        Ok(())
    })?;
    Ok(contested)
}

/// Withholds, in `contested`, the filled proposals on a matched group's
/// nets, and where `bare` the unfilled ones too, unless every member with
/// nets of its own takes them alike (the old relaxed_rules.py's `_match_fills`).
fn match_fills(
    proposals: &[Proposal],
    contested: &mut BTreeMap<usize, String>,
    matched_groups: &[Vec<HashSet<String>>],
    bare: bool,
) {
    loop {
        let mut withheld: BTreeSet<usize> = BTreeSet::new();
        for group in matched_groups {
            let mut filled: Vec<usize> = Vec::new();
            let mut views: Vec<HashMap<Signature, usize>> = Vec::new();
            for nets in group {
                if nets.is_empty() {
                    continue;
                }
                let mut view: HashMap<Signature, usize> = HashMap::new();
                for (number, proposal) in proposals.iter().enumerate() {
                    if (proposal.fills.is_empty() && !bare) || contested.contains_key(&number) {
                        continue;
                    }
                    for pad in proposal.drawn() {
                        if member_holds(nets, &pad.net) {
                            *view.entry(signature(&pad, &proposal.fills)).or_default() += 1;
                            filled.push(number);
                        }
                    }
                }
                views.push(view);
            }
            if views.iter().skip(1).any(|view| *view != views[0]) {
                withheld.extend(filled);
            }
        }
        let clusters: HashSet<usize> = withheld
            .iter()
            .filter_map(|&number| proposals[number].cluster)
            .collect();
        for (number, proposal) in proposals.iter().enumerate() {
            if proposal.cluster.is_some_and(|c| clusters.contains(&c))
                && !contested.contains_key(&number)
            {
                withheld.insert(number);
            }
        }
        if withheld.is_empty() {
            return;
        }
        for number in withheld {
            contested.entry(number).or_insert_with(|| {
                if proposals[number].fills.is_empty() {
                    MATCHED_PAD.into()
                } else {
                    MATCHED_FILL.into()
                }
            });
        }
    }
}

/// The key of an end's outcome: its cut, its line's layer, and whether the
/// line runs along y.
type EndKey = (Kept, String, bool);

/// A found landing: the cut, by its place, the cut, its line and its pad.
type Found = (usize, Scoped, Scoped, Scoped);

/// Each end's latest outcome by its key, with the order in which the key
/// was first decided, which Python's dict kept as a key's value was
/// replaced: the outcomes come in a canonical order, two keys that tie in
/// it, as two cuts of one rectangle but for `relaxed_strip` do, in that
/// order (commit 3005a3253).
#[derive(Default)]
struct Decided {
    outcomes: HashMap<EndKey, (usize, EndPad)>,
}

impl Decided {
    fn insert(&mut self, key: EndKey, outcome: EndPad) {
        let next = self.outcomes.len();
        match self.outcomes.get_mut(&key) {
            Some(entry) => entry.1 = outcome,
            None => {
                self.outcomes.insert(key, (next, outcome));
            }
        }
    }

    fn get(&self, key: &EndKey) -> Option<&EndPad> {
        self.outcomes.get(key).map(|(_, outcome)| outcome)
    }

    /// The outcomes by their cuts in `_shape_key`'s order, then their
    /// lines' layers and directions, then the order of deciding.
    fn into_sorted(self) -> Vec<EndPad> {
        let mut found: Vec<(EndKey, (usize, EndPad))> = self.outcomes.into_iter().collect();
        found.sort_by(|(a, (i, _)), (b, (j, _))| {
            key_order(&a.0, &b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| i.cmp(j))
        });
        found.into_iter().map(|(_, (_, outcome))| outcome).collect()
    }
}

/// The key by which mirroring finds a landing's image: the cut's net, the
/// cut's and the line's layers, and the cut's and the pad's rectangles.
type LandingKey = (String, String, String, Rect, Rect);

/// The end pads that `cuts` take among `obstacles`, in `_in_order`'s
/// order, at the landings that `candidates` reads, with the fill that
/// closes their notches, and why those not drawn aren't (the old relaxed_rules.py's
/// `end_pads`): the latest outcome of each cut's end on a conductor, along
/// or across x, in a canonical order. `tech` reads the cuts' landings, the
/// pads' pieces and the notch sites, and the room its own rules.
///
/// The fixed-slice entry point performs no dynamic cut discovery; every
/// returned [`EndPad::cut`] is guaranteed to index into `cuts`. Callers that
/// discover foreign cuts as pads are added must use [`end_pads_discovering`].
#[allow(clippy::too_many_arguments)]
pub fn end_pads<E>(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    cuts: &[Scoped],
    obstacles: &[Scoped],
    options: &Options<'_>,
    candidates: &mut dyn Candidates<E>,
) -> Result<Vec<EndPad>, Stop<E>> {
    let mut all = cuts.to_vec();
    end_pads_core(
        tech, room_tech, room, &mut all, obstacles, options, candidates, None,
    )
}

/// Like [`end_pads`], calling `discover` on each pad and notch fill added
/// during a round to enroll newly reached foreign cuts into `cuts` and
/// schedule affected cut/conductor pairs (including cuts already enrolled on
/// another conductor). Each returned [`EndPad::cut`] indexes into the updated
/// `cuts`.
#[allow(clippy::too_many_arguments)]
pub fn end_pads_discovering<E>(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    cuts: &mut Vec<Scoped>,
    obstacles: &[Scoped],
    options: &Options<'_>,
    candidates: &mut dyn Candidates<E>,
    discover: &mut dyn FnMut(&Kept) -> Vec<Scoped>,
) -> Result<Vec<EndPad>, Stop<E>> {
    end_pads_core(
        tech,
        room_tech,
        room,
        cuts,
        obstacles,
        options,
        candidates,
        Some(discover),
    )
}

/// Callback discovering foreign cuts affected by a pad or fill added during a round.
type Discover<'a> = &'a mut dyn FnMut(&Kept) -> Vec<Scoped>;

/// Surviving drawing state returned by `reconcile_surviving`.
struct Surviving {
    kept: Vec<EndPad>,
    by_net: Nets,
    near: Option<Near>,
    unjudged: Vec<usize>,
    has_missing_end: bool,
}

/// Mutable state carried across rounds of `end_pads_core`.
struct RoundState {
    near: Near,
    joined: Joined,
    by_net: Nets,
    decided: Decided,
    added_shapes: HashSet<Kept>,
    /// Ends whose pad was intentionally withdrawn by `withdrawn_notches`,
    /// never reopened during post-withdrawal re-judging.
    withdrawn_keys: HashSet<EndKey>,
    /// Ends whose previously drawn pad was overwritten by a later round's
    /// padless outcome, paired with the rejected replacement pad so
    /// `reconcile_surviving` can revalidate whether the blocker still holds
    /// against the surviving geometry.
    replaced_pads: HashMap<EndKey, Kept>,
}

impl RoundState {
    /// Records `outcome` under `k`. When a padless outcome replaces a
    /// previously drawn pad, remembers `rejected_pad` so reconciliation can
    /// keep permanent replacement blockers (such as `lower` against an
    /// obstacle) while revalidating blockers caused by vanished provisional pads.
    fn record(&mut self, k: EndKey, outcome: EndPad, rejected_pad: Option<&Kept>) {
        if outcome.pad.is_some() {
            self.replaced_pads.remove(&k);
        } else if self.decided.get(&k).is_some_and(|prev| prev.pad.is_some())
            && let Some(pad) = rejected_pad
        {
            self.replaced_pads.insert(k.clone(), pad.clone());
        }
        self.decided.insert(k, outcome);
    }
}

/// Spatial indices of all enrolled cuts by net, built lazily if a cascade runs
/// past round 4 (or during post-withdrawal re-judging), supporting both local
/// proximity queries (`by_window`) and component-merge queries (`by_rect`).
#[derive(Default)]
struct EnrolledCutIndex {
    by_window: HashMap<String, (Near, Vec<usize>)>,
    by_rect: HashMap<String, (Near, Vec<usize>)>,
}

impl EnrolledCutIndex {
    fn build(cuts: &[Scoped]) -> EnrolledCutIndex {
        let mut idx = EnrolledCutIndex::default();
        for (i, cut) in cuts.iter().enumerate() {
            idx.insert(i, cut);
        }
        idx
    }

    fn insert(&mut self, cut_idx: usize, cut: &Scoped) {
        let r = spanned(&cut.shape.rect);
        let reach = i64::try_from(end_pad_window(&cut.shape.rect)).unwrap_or(i64::MAX);
        let window = Rect::new(
            r.x0.saturating_sub(reach),
            r.y0.saturating_sub(reach),
            r.x1.saturating_add(reach),
            r.y1.saturating_add(reach),
        );
        let (near, entries) = self.by_window.entry(cut.shape.net.clone()).or_default();
        near.add(Kept {
            layer: String::new(),
            rect: window,
            net: cut.shape.net.clone(),
            relaxed_strip: false,
        });
        entries.push(cut_idx);

        let (rect_near, rect_entries) = self.by_rect.entry(cut.shape.net.clone()).or_default();
        rect_near.add(Kept {
            layer: String::new(),
            rect: r,
            net: cut.shape.net.clone(),
            relaxed_strip: false,
        });
        rect_entries.push(cut_idx);
    }

    fn within_window(&self, net: &str, rect: &Rect, out: &mut Vec<usize>) {
        if let Some((near, entries)) = self.by_window.get(net) {
            for hit in near.indices(&[""], &spanned(rect), 0) {
                out.push(entries[hit]);
            }
        }
    }

    fn overlapping_any(&self, net: &str, rects: &[Rect], cuts: &[Scoped], out: &mut Vec<usize>) {
        let Some((near, entries)) = self.by_rect.get(net) else {
            return;
        };
        for rect in rects {
            let span = spanned(rect);
            for hit in near.indices(&[""], &span, 0) {
                let idx = entries[hit];
                let c = &cuts[idx].shape.rect;
                if rect.x0 < c.x1 && c.x0 < rect.x1 && rect.y0 < c.y1 && c.y0 < rect.y1 {
                    out.push(idx);
                }
            }
        }
    }
}

/// `cut_indices` together with any mirror-image cuts present in `cut_index`.
fn expand_mirrors(
    cut_indices: Vec<usize>,
    cuts: &[Scoped],
    cut_index: &HashMap<(String, String, Rect), usize>,
    axes: &[Mirror],
    image_of: &dyn Fn(&str) -> String,
) -> Result<Vec<usize>, Failure> {
    let mut expanded = cut_indices;
    if axes.is_empty() {
        return Ok(expanded);
    }
    let mut i = 0;
    while i < expanded.len() {
        let cut = &cuts[expanded[i]].shape;
        let image_net = image_of(&cut.net);
        for &(axis, center) in axes {
            let reflected = mirror(&cut.rect, axis, center)?;
            let key = (cut.layer.clone(), image_net.clone(), reflected);
            if let Some(&partner) = cut_index.get(&key)
                && !expanded.contains(&partner)
            {
                expanded.push(partner);
            }
        }
        i += 1;
    }
    Ok(expanded)
}

#[allow(clippy::too_many_arguments)]
fn run_rounds<E>(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    cuts: &mut Vec<Scoped>,
    ordered: &mut Vec<usize>,
    cut_index: &mut HashMap<(String, String, Rect), usize>,
    options: &Options<'_>,
    candidates: &mut dyn Candidates<E>,
    discover: &mut Option<Discover<'_>>,
    state: &mut RoundState,
    is_retry: bool,
    initial_active: Option<Vec<usize>>,
) -> Result<(), Stop<E>> {
    let images = options.images;
    let judge = Judge { room_tech, room };
    let key = |cut: &Scoped, line: &Scoped| -> EndKey {
        (
            cut.shape.clone(),
            line.shape.layer.clone(),
            vertical(&line.shape),
        )
    };
    let axes = stated_axes(&room.bbox, images);
    let image_of = |net: &str| -> String { images.get(net).cloned().unwrap_or_else(|| net.into()) };
    let pad_of = |cut: usize, line: &Scoped, why: &str| EndPad {
        cut,
        line: line.clone(),
        pad: None,
        why: why.into(),
        fills: Vec::new(),
    };
    let fill_stated =
        |line: &Scoped, cut: &Scoped| stated(options.no_notch_fill, line, cut, options.cut_vias);
    // Built lazily if a cascade runs past round 4 (or during post-withdrawal
    // re-judging) so cuts affected locally or via component merges are
    // scheduled without rescanning every enrolled cut.
    let mut enrolled_index: Option<EnrolledCutIndex> = None;
    let mut active_cuts = initial_active;
    let mut round = 0usize;
    loop {
        if round >= 4 + 4 * cuts.len().max(1) {
            break;
        }
        round += 1;
        let scan: Vec<usize> = match &active_cuts {
            Some(active) => active.clone(),
            None => ordered.clone(),
        };
        let mut found: Vec<Found> = Vec::new();
        for number in scan {
            let cut = &cuts[number];
            let shapes = state.by_net.get(&cut.shape.net);
            let cut_view = relaxed_room::view_under(tech, &cut.shape.rect, &state.near)?;
            let cut_tech = cut_view.as_ref().unwrap_or(tech);
            for (line, pad) in candidates.read(cut_tech, number, cut, shapes)? {
                let k = key(cut, &line);
                let fresh = match state.decided.get(&k) {
                    None => true,
                    Some(_) if is_retry && state.withdrawn_keys.contains(&k) => false,
                    Some(outcome) => outcome.line.shape != line.shape,
                };
                if fresh {
                    found.push((number, cut.clone(), line, pad));
                }
            }
        }
        // When a member of a mirror group becomes eligible in a later round or
        // retry, reopen any mirror partner that previously received
        // `NO_IMAGE_PAD` (and was not intentionally withdrawn) so the mirror
        // group is judged together as a unit.
        if !found.is_empty() && !axes.is_empty() {
            let mut in_found: HashSet<EndKey> =
                found.iter().map(|(_, c, l, _)| key(c, l)).collect();
            let mut reopened_cuts: HashSet<usize> = HashSet::new();
            let mut i = 0;
            while i < found.len() {
                let (c_layer, c_net, c_rect, l_layer, l_vert) = {
                    let (_, c, l, _) = &found[i];
                    (
                        c.shape.layer.clone(),
                        c.shape.net.clone(),
                        c.shape.rect,
                        l.shape.layer.clone(),
                        vertical(&l.shape),
                    )
                };
                let image_net = image_of(&c_net);
                for &(axis, center) in &axes {
                    let reflected = mirror(&c_rect, axis, center)?;
                    let Some(&partner_idx) =
                        cut_index.get(&(c_layer.clone(), image_net.clone(), reflected))
                    else {
                        continue;
                    };
                    let partner_cut = &cuts[partner_idx];
                    let partner_key = (partner_cut.shape.clone(), l_layer.clone(), l_vert);
                    if in_found.contains(&partner_key)
                        || state.withdrawn_keys.contains(&partner_key)
                    {
                        continue;
                    }
                    let reopen = state.decided.get(&partner_key).is_some_and(|o| {
                        o.pad.is_none() && matches!(o.why.as_str(), NO_IMAGE_PAD | AMBIGUOUS_IMAGE)
                    });
                    if reopen && reopened_cuts.insert(partner_idx) {
                        let shapes = state.by_net.get(&partner_cut.shape.net);
                        let partner_view =
                            relaxed_room::view_under(tech, &partner_cut.shape.rect, &state.near)?;
                        let partner_tech = partner_view.as_ref().unwrap_or(tech);
                        for (line, pad) in
                            candidates.read(partner_tech, partner_idx, partner_cut, shapes)?
                        {
                            let k = key(partner_cut, &line);
                            if !in_found.contains(&k)
                                && !state.withdrawn_keys.contains(&k)
                                && state.decided.get(&k).is_some_and(|o| {
                                    o.pad.is_none()
                                        && matches!(o.why.as_str(), NO_IMAGE_PAD | AMBIGUOUS_IMAGE)
                                })
                            {
                                in_found.insert(k);
                                found.push((partner_idx, partner_cut.clone(), line, pad));
                            }
                        }
                    }
                }
                i += 1;
            }
            if !reopened_cuts.is_empty() {
                found.sort_by(|(_, ca, la, _), (_, cb, lb, _)| {
                    key_order(&ca.shape, &cb.shape)
                        .then_with(|| la.shape.layer.cmp(&lb.shape.layer))
                        .then_with(|| vertical(&la.shape).cmp(&vertical(&lb.shape)))
                });
            }
        }
        let keys: Vec<LandingKey> = found
            .iter()
            .map(|(_, cut, line, pad)| {
                (
                    cut.shape.net.clone(),
                    cut.shape.layer.clone(),
                    line.shape.layer.clone(),
                    cut.shape.rect,
                    pad.shape.rect,
                )
            })
            .collect();
        let mut mirrored: Vec<Vec<(Mirror, LandingKey)>> = Vec::new();
        for (_, cut, line, pad) in &found {
            let mut each = Vec::new();
            for &(axis, center) in &axes {
                each.push((
                    (axis, center),
                    (
                        image_of(&cut.shape.net),
                        cut.shape.layer.clone(),
                        line.shape.layer.clone(),
                        mirror(&cut.shape.rect, axis, center)?,
                        mirror(&pad.shape.rect, axis, center)?,
                    ),
                ));
            }
            mirrored.push(each);
        }
        let mut proposals: Vec<Proposal> = Vec::new();
        for mirror_group in mirror_groups(&keys, &mirrored) {
            let group: Vec<&Found> = mirror_group.numbers.iter().map(|&n| &found[n]).collect();
            let (_, cut, line, _) = group[0];
            if !mirror_group.closed {
                for (n, c, l, p) in &group {
                    state.record(key(c, l), pad_of(*n, l, AMBIGUOUS_IMAGE), Some(&p.shape));
                }
                continue;
            }
            if group.len() == 1 && image_of(&cut.shape.net) != cut.shape.net {
                state.record(
                    key(cut, line),
                    pad_of(group[0].0, line, NO_IMAGE_PAD),
                    Some(&group[0].3.shape),
                );
                continue;
            }
            let covered: Vec<bool> = group
                .iter()
                .map(|(_, c, l, _)| stated(options.no_end_pads, l, c, options.cut_vias))
                .collect();
            if covered.iter().any(|&c| c) {
                // A member that a statement covers is its; a foreign one, a
                // subcell's, that only its mirror image's statement keeps
                // unpadded is kept by the mirror alone (`IMAGE_STATED`).
                for ((n, c, l, p), own) in group.iter().zip(&covered) {
                    let blocked = *own || (c.scope.is_empty() && l.scope.is_empty());
                    let why = if blocked {
                        options.stated_why
                    } else {
                        IMAGE_STATED
                    };
                    state.record(key(c, l), pad_of(*n, l, why), Some(&p.shape));
                }
                continue;
            }
            // A pad that the metal there already covers needs no drawing, and
            // leaves its mirror image's to its own room.
            let mut whys: Vec<String> = Vec::new();
            for (_, c, l, p) in &group {
                let mut w = relaxed_fill::pad_blocker_with_origin(
                    room_tech,
                    room,
                    l.shape.rect,
                    p.shape.metal(),
                    &state.near,
                )?;
                if w.is_empty() && checked_site_blocks(room, &c.shape, &p.shape) {
                    w = CHECKED_SITE.into();
                }
                whys.push(w);
            }
            let blocked = |whys: &[String]| whys.iter().any(|w| !w.is_empty() && w != COVERED);
            if !blocked(&whys) {
                // The group's pads keep their room from each other too.
                for i in 0..group.len() {
                    for j in 0..group.len() {
                        if i == j || !whys[i].is_empty() {
                            continue;
                        }
                        let (p, other) = (&group[i].3.shape, &group[j].3.shape);
                        if p.net == other.net && narrow_corner(&p.rect, &other.rect) {
                            whys[i] = CORNER_NECK.into();
                            continue;
                        }
                        let why = relaxed_room::pair_blocker(
                            room_tech,
                            room,
                            p.metal(),
                            other.metal(),
                            &state.near,
                        )?;
                        if !why.is_empty() && why != PLATE_SPACE && why != WIDE_STUB_SPACE {
                            whys[i] = SPACING.into();
                        }
                    }
                }
            }
            if blocked(&whys) {
                for ((n, c, l, p), why) in group.iter().zip(&whys) {
                    let why = if why.is_empty() {
                        IMAGE_PAD_BLOCKED
                    } else {
                        why.as_str()
                    };
                    state.record(key(c, l), pad_of(*n, l, why), Some(&p.shape));
                }
                continue;
            }
            let mut proposal = Proposal {
                members: group
                    .iter()
                    .zip(&whys)
                    .map(|((n, c, l, p), why)| (*n, c.clone(), l.clone(), p.clone(), why.clone()))
                    .collect(),
                fills: Vec::new(),
                axes: mirror_group.axes.clone(),
                cluster: None,
                partnered: BTreeSet::new(),
            };
            let drawn = proposal.drawn();
            let (fills, why) = notch_fill(room_tech, room, &drawn, &state.near, &mut state.joined)?;
            let mut why = if why.is_empty() {
                why
            } else {
                format!("{NOTCH}{why}")
            };
            if why.is_empty()
                && fills.iter().any(|f| {
                    group
                        .iter()
                        .any(|(_, c, _, _)| checked_site_blocks(room, &c.shape, f))
                })
            {
                why = CHECKED_SITE.into();
            }
            if why.is_empty() && options.keep_pins {
                let metals: Vec<Metal<'_>> = drawn.iter().chain(&fills).map(Kept::metal).collect();
                if on_pin(room, &metals) {
                    why = ON_PIN.into();
                }
            }
            if why.is_empty() && !fills.is_empty() {
                let kept: Vec<bool> = group.iter().map(|(_, c, l, _)| fill_stated(l, c)).collect();
                if kept.iter().any(|&k| k) {
                    // A member that the statement covers is its; a foreign one
                    // that only its image's statement keeps unfilled is kept
                    // by its partner (`PARTNER_FILL_STATED`).
                    for ((n, c, l, p), own) in group.iter().zip(&kept) {
                        let held = *own || (c.scope.is_empty() && l.scope.is_empty());
                        let why = if held {
                            STATED_FILL
                        } else {
                            PARTNER_FILL_STATED
                        };
                        state.record(key(c, l), pad_of(*n, l, why), Some(&p.shape));
                    }
                    continue;
                }
                if !symmetric(&fills, &proposal.axes)? {
                    why = IMAGE_FILL.into();
                }
            }
            if why.is_empty() {
                for p in &drawn {
                    if near_plate(room_tech, room, &p.layer, &[p.rect], &state.near)? {
                        why = PLATE_SPACE.into();
                        break;
                    }
                }
            }
            if why.is_empty() {
                for p in &drawn {
                    if near_wide_stub(room_tech, room, p.metal(), &[p.rect], &state.near)? {
                        why = WIDE_STUB_SPACE.into();
                        break;
                    }
                }
            }
            if !why.is_empty() {
                for (n, c, l, p) in &group {
                    state.record(key(c, l), pad_of(*n, l, &why), Some(&p.shape));
                }
                continue;
            }
            proposal.fills = fills;
            proposals.push(proposal);
        }
        let mut contested = contested_pads(
            &judge,
            &mut proposals,
            &state.near,
            &mut state.joined,
            &fill_stated,
        )?;
        if options.keep_pins {
            // A cluster's fill too keeps off its net's pins.
            for (number, proposal) in proposals.iter().enumerate() {
                let metals: Vec<Metal<'_>> = proposal.fills.iter().map(Kept::metal).collect();
                if !contested.contains_key(&number) && on_pin(room, &metals) {
                    contested.insert(number, ON_PIN.into());
                }
            }
        }
        match_fills(
            &proposals,
            &mut contested,
            options.matched_groups,
            options.match_pads,
        );
        let mut added = false;
        let mut newly_ordered = false;
        let mut next_affected: Vec<usize> = Vec::new();
        // A cluster's fill is on each of its proposals, and drawn once.
        let mut filled: HashSet<Kept> = HashSet::new();
        for (number, proposal) in proposals.iter().enumerate() {
            let left = contested.get(&number);
            for (i, (n, c, l, p, why)) in proposal.members.iter().enumerate() {
                let outcome = match left {
                    Some(left) => {
                        let left = if left == STATED_FILL && proposal.partnered.contains(&i) {
                            PARTNER_FILL_STATED
                        } else {
                            left.as_str()
                        };
                        pad_of(*n, l, left)
                    }
                    None if !why.is_empty() => pad_of(*n, l, why),
                    None => EndPad {
                        cut: *n,
                        line: l.clone(),
                        pad: Some(p.clone()),
                        why: String::new(),
                        fills: proposal.fills.clone(),
                    },
                };
                state.record(key(c, l), outcome, Some(&p.shape));
            }
            if left.is_none() {
                let fresh: Vec<Kept> = proposal
                    .fills
                    .iter()
                    .filter(|f| !filled.contains(*f))
                    .cloned()
                    .collect();
                filled.extend(fresh.iter().cloned());
                for shape in proposal
                    .pads()
                    .into_iter()
                    .chain(fresh.into_iter().map(Scoped::made))
                {
                    state.added_shapes.insert(shape.shape.clone());
                    add_joined(tech, &mut state.joined, &shape.shape);
                    state.near.add(shape.shape.clone());
                    if let Some(discover) = discover.as_deref_mut() {
                        for found_cut in discover(&shape.shape) {
                            let cut_key = (
                                found_cut.shape.layer.clone(),
                                found_cut.shape.net.clone(),
                                found_cut.shape.rect,
                            );
                            let idx = match cut_index.get(&cut_key) {
                                Some(&idx) => idx,
                                None => {
                                    let idx = cuts.len();
                                    if let Some(enrolled) = enrolled_index.as_mut() {
                                        enrolled.insert(idx, &found_cut);
                                    }
                                    cuts.push(found_cut);
                                    cut_index.insert(cut_key, idx);
                                    ordered.push(idx);
                                    newly_ordered = true;
                                    idx
                                }
                            };
                            next_affected.push(idx);
                        }
                    }
                    let track_late = round >= 4 || is_retry;
                    let shape_net = shape.shape.net.clone();
                    let shape_rect = shape.shape.rect;
                    let merged = state.by_net.push_checking_merge(shape, track_late);
                    if track_late {
                        let enrolled =
                            enrolled_index.get_or_insert_with(|| EnrolledCutIndex::build(cuts));
                        enrolled.within_window(&shape_net, &shape_rect, &mut next_affected);
                        if let Some(merged_rects) = merged {
                            enrolled.overlapping_any(
                                &shape_net,
                                &merged_rects,
                                cuts,
                                &mut next_affected,
                            );
                        }
                    }
                    added = true;
                }
            }
        }
        if newly_ordered {
            ordered.sort_by(|&a, &b| key_order(&cuts[a].shape, &cuts[b].shape));
        }
        if !added {
            break;
        }
        if round >= 4 || is_retry {
            if next_affected.is_empty() {
                break;
            }
            let mut expanded = expand_mirrors(next_affected, cuts, cut_index, &axes, &image_of)?;
            expanded.sort_by(|&a, &b| key_order(&cuts[a].shape, &cuts[b].shape));
            expanded.dedup();
            active_cuts = Some(expanded);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn end_pads_core<E>(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    cuts: &mut Vec<Scoped>,
    obstacles: &[Scoped],
    options: &Options<'_>,
    candidates: &mut dyn Candidates<E>,
    mut discover: Option<Discover<'_>>,
) -> Result<Vec<EndPad>, Stop<E>> {
    let images = options.images;
    let mut ordered: Vec<usize> = (0..cuts.len()).collect();
    ordered.sort_by(|&a, &b| key_order(&cuts[a].shape, &cuts[b].shape));
    let mut cut_index: HashMap<(String, String, Rect), usize> = cuts
        .iter()
        .enumerate()
        .map(|(i, c)| {
            (
                (c.shape.layer.clone(), c.shape.net.clone(), c.shape.rect),
                i,
            )
        })
        .collect();
    let mut state = RoundState {
        near: index_of(obstacles.iter().map(|o| &o.shape)),
        joined: joined_of(tech, obstacles.iter().map(|o| &o.shape)),
        by_net: Nets::of(obstacles),
        decided: Decided::default(),
        added_shapes: HashSet::new(),
        withdrawn_keys: HashSet::new(),
        replaced_pads: HashMap::new(),
    };
    let key = |cut: &Scoped, line: &Scoped| -> EndKey {
        (
            cut.shape.clone(),
            line.shape.layer.clone(),
            vertical(&line.shape),
        )
    };
    run_rounds(
        tech,
        room_tech,
        room,
        cuts,
        &mut ordered,
        &mut cut_index,
        options,
        candidates,
        &mut discover,
        &mut state,
        false,
        None,
    )?;
    let mut withdrawn_keys = state.withdrawn_keys;
    let mut replaced_pads = state.replaced_pads;
    let before = state.decided.into_sorted();
    let had_pad: HashSet<EndKey> = before
        .iter()
        .filter(|o| o.pad.is_some())
        .map(|o| key(&cuts[o.cut], &o.line))
        .collect();
    let mut outcomes = withdrawn_notches(
        tech,
        room_tech,
        room,
        before,
        cuts,
        obstacles,
        images,
        options.matched_groups,
    )?;
    for o in &outcomes {
        if o.pad.is_none() {
            let k = key(&cuts[o.cut], &o.line);
            if had_pad.contains(&k) {
                withdrawn_keys.insert(k);
            }
        }
    }
    type OutcomeEntry = (
        usize,
        String,
        bool,
        Option<Rect>,
        Vec<(String, Rect)>,
        String,
    );
    type RetryState = (usize, Vec<OutcomeEntry>, Vec<usize>);
    let outcome_snapshot = |list: &[EndPad]| -> Vec<OutcomeEntry> {
        list.iter()
            .map(|o| {
                let mut fills: Vec<(String, Rect)> =
                    o.fills.iter().map(|f| (f.layer.clone(), f.rect)).collect();
                fills.sort();
                (
                    o.cut,
                    o.line.shape.layer.clone(),
                    vertical(&o.line.shape),
                    o.pad.as_ref().map(|p| p.shape.rect),
                    fills,
                    o.why.clone(),
                )
            })
            .collect()
    };
    let mut seen_states: HashSet<RetryState> = HashSet::new();
    let axes = stated_axes(&room.bbox, images);
    let image_of = |net: &str| -> String { images.get(net).cloned().unwrap_or_else(|| net.into()) };
    let mut added_shapes = state.added_shapes;
    let mut pass = 0usize;
    loop {
        let Surviving {
            kept,
            by_net: surviving_by_net,
            near: surviving_near,
            unjudged: unjudged_cuts,
            has_missing_end,
        } = reconcile_surviving(
            tech,
            room_tech,
            room,
            &outcomes,
            cuts,
            &ordered,
            obstacles,
            &added_shapes,
            &withdrawn_keys,
            &replaced_pads,
            candidates,
        )?;
        if unjudged_cuts.is_empty() {
            return Ok(kept);
        }
        let repeated = !seen_states.insert((
            cuts.len(),
            outcome_snapshot(&outcomes),
            unjudged_cuts.clone(),
        ));
        if (repeated && !has_missing_end) || pass >= 4 + 4 * cuts.len().max(1) {
            let Surviving {
                kept: finalized, ..
            } = reconcile_surviving(
                tech,
                room_tech,
                room,
                &outcomes,
                cuts,
                &ordered,
                obstacles,
                &HashSet::new(),
                &withdrawn_keys,
                &replaced_pads,
                candidates,
            )?;
            return Ok(finalized);
        }
        pass += 1;
        let mut surviving_joined = joined_of(tech, obstacles.iter().map(|o| &o.shape));
        let mut drawn: HashSet<Kept> = HashSet::new();
        let mut decided = Decided::default();
        for outcome in &kept {
            let cut = &cuts[outcome.cut];
            decided.insert(key(cut, &outcome.line), outcome.clone());
            let fills = outcome.fills.iter().cloned().map(Scoped::made);
            for shape in outcome.pad.iter().cloned().chain(fills) {
                if drawn.insert(shape.shape.clone()) {
                    add_joined(tech, &mut surviving_joined, &shape.shape);
                }
            }
        }
        let mut active = expand_mirrors(unjudged_cuts, cuts, &cut_index, &axes, &image_of)?;
        active.sort_by(|&a, &b| key_order(&cuts[a].shape, &cuts[b].shape));
        active.dedup();
        let mut retry = RoundState {
            near: surviving_near.expect("near built when unjudged_cuts is non-empty"),
            joined: surviving_joined,
            by_net: surviving_by_net,
            decided,
            added_shapes: drawn,
            withdrawn_keys,
            replaced_pads,
        };
        run_rounds(
            tech,
            room_tech,
            room,
            cuts,
            &mut ordered,
            &mut cut_index,
            options,
            candidates,
            &mut discover,
            &mut retry,
            true,
            Some(active),
        )?;
        withdrawn_keys = retry.withdrawn_keys;
        replaced_pads = retry.replaced_pads;
        added_shapes = retry.added_shapes;
        let before = retry.decided.into_sorted();
        let had_pad: HashSet<EndKey> = before
            .iter()
            .filter(|o| o.pad.is_some())
            .map(|o| key(&cuts[o.cut], &o.line))
            .collect();
        outcomes = withdrawn_notches(
            tech,
            room_tech,
            room,
            before,
            cuts,
            obstacles,
            images,
            options.matched_groups,
        )?;
        for o in &outcomes {
            if o.pad.is_none() {
                let k = key(&cuts[o.cut], &o.line);
                if had_pad.contains(&k) {
                    withdrawn_keys.insert(k);
                }
            }
        }
    }
}

/// Reconciles `outcomes` with the surviving drawing (`obstacles` plus the pads
/// and fills that survived the rounds and `withdrawn_notches`): drops padless
/// outcomes whose end the surviving drawing no longer reads; when any round
/// pad/fill did not survive, keeps intentional withdrawals (`withdrawn_keys`),
/// still-blocked replacement failures (`replaced_pads`), and still-covered
/// `COVERED` outcomes, reopens padless outcomes whose blocking geometry or
/// mirror-partner decisions disappeared, and returns all cut indices whose
/// surviving ends are not yet represented in `kept` for full re-judging (the
/// old relaxed_rules.py's `_still_ends`).
#[allow(clippy::too_many_arguments)]
fn reconcile_surviving<E>(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    outcomes: &[EndPad],
    cuts: &[Scoped],
    ordered: &[usize],
    obstacles: &[Scoped],
    added_shapes: &HashSet<Kept>,
    withdrawn_keys: &HashSet<EndKey>,
    replaced_pads: &HashMap<EndKey, Kept>,
    candidates: &mut dyn Candidates<E>,
) -> Result<Surviving, Stop<E>> {
    let mut by_net = Nets::of(obstacles);
    let mut drawn: HashSet<Kept> = HashSet::new();
    for outcome in outcomes {
        let fills = outcome.fills.iter().cloned().map(Scoped::made);
        for shape in outcome.pad.iter().cloned().chain(fills) {
            if drawn.insert(shape.shape.clone()) {
                by_net.push(shape);
            }
        }
    }
    let shapes_dropped = added_shapes.iter().any(|s| !drawn.contains(s));
    let surviving_near = if shapes_dropped {
        let mut near = index_of(obstacles.iter().map(|o| &o.shape));
        for shape in &drawn {
            near.add(shape.clone());
        }
        Some(near)
    } else {
        None
    };
    let marker_near = markers_index(tech, obstacles.iter().map(|o| &o.shape));
    let mut read_cache: HashMap<usize, Vec<(Scoped, Scoped)>> = HashMap::new();
    let ensure_read = |number: usize,
                       read_cache: &mut HashMap<usize, Vec<(Scoped, Scoped)>>,
                       candidates: &mut dyn Candidates<E>|
     -> Result<(), Stop<E>> {
        if let std::collections::hash_map::Entry::Vacant(e) = read_cache.entry(number) {
            let cut = &cuts[number];
            let shapes = by_net.get(&cut.shape.net);
            let cut_view = relaxed_room::view_under(tech, &cut.shape.rect, &marker_near)?;
            let cut_tech = cut_view.as_ref().unwrap_or(tech);
            let read = candidates.read(cut_tech, number, cut, shapes)?;
            e.insert(read);
        }
        Ok(())
    };
    let mut kept = Vec::new();
    for outcome in outcomes {
        if outcome.pad.is_some() {
            kept.push(outcome.clone());
            continue;
        }
        let line = &outcome.line.shape;
        let want = (line.layer.as_str(), vertical(line));
        if !shapes_dropped {
            if outcome.why != COVERED {
                ensure_read(outcome.cut, &mut read_cache, candidates)?;
                if !read_cache[&outcome.cut]
                    .iter()
                    .any(|(l, _)| (l.shape.layer.as_str(), vertical(&l.shape)) == want)
                {
                    continue;
                }
            }
            kept.push(outcome.clone());
            continue;
        }
        let end_key = (
            cuts[outcome.cut].shape.clone(),
            line.layer.clone(),
            vertical(line),
        );
        if outcome.why == COVERED {
            ensure_read(outcome.cut, &mut read_cache, candidates)?;
            if let Some((found_line, found_pad)) = read_cache[&outcome.cut]
                .iter()
                .find(|(l, _)| (l.shape.layer.as_str(), vertical(&l.shape)) == want)
            {
                let near = surviving_near
                    .as_ref()
                    .expect("near built when shapes_dropped");
                if relaxed_fill::pad_blocker_with_origin(
                    room_tech,
                    room,
                    found_line.shape.rect,
                    found_pad.shape.metal(),
                    near,
                )? == COVERED
                {
                    kept.push(outcome.clone());
                }
            } else if cuts[outcome.cut].own {
                kept.push(outcome.clone());
            }
            continue;
        }
        if withdrawn_keys.contains(&end_key) {
            ensure_read(outcome.cut, &mut read_cache, candidates)?;
            if let Some((surviving_line, _)) = read_cache[&outcome.cut]
                .iter()
                .find(|(l, _)| (l.shape.layer.as_str(), vertical(&l.shape)) == want)
            {
                let mut updated = outcome.clone();
                updated.line = surviving_line.clone();
                kept.push(updated);
            }
            continue;
        }
        if let Some(rejected_pad) = replaced_pads.get(&end_key) {
            ensure_read(outcome.cut, &mut read_cache, candidates)?;
            if let Some((surviving_line, surviving_pad)) = read_cache[&outcome.cut]
                .iter()
                .find(|(l, _)| (l.shape.layer.as_str(), vertical(&l.shape)) == want)
            {
                let surviving = &surviving_pad.shape;
                if surviving.rect == rejected_pad.rect {
                    let near = surviving_near
                        .as_ref()
                        .expect("near built when shapes_dropped");
                    let current_why = relaxed_fill::pad_blocker_with_origin(
                        room_tech,
                        room,
                        surviving_line.shape.rect,
                        surviving.metal(),
                        near,
                    )?;
                    let still_blocked = if !current_why.is_empty() {
                        current_why == outcome.why
                    } else if outcome.why == CHECKED_SITE {
                        checked_site_blocks(room, &cuts[outcome.cut].shape, surviving)
                    } else if outcome.why == PLATE_SPACE {
                        near_plate(room_tech, room, &surviving.layer, &[surviving.rect], near)?
                    } else if outcome.why == WIDE_STUB_SPACE {
                        near_wide_stub(room_tech, room, surviving.metal(), &[surviving.rect], near)?
                    } else {
                        false
                    };
                    if still_blocked {
                        let mut updated = outcome.clone();
                        updated.line = surviving_line.clone();
                        kept.push(updated);
                    }
                }
            }
        }
    }
    let mut unjudged_cuts = Vec::new();
    let mut has_missing_end = false;
    if shapes_dropped {
        let present: HashSet<EndKey> = kept
            .iter()
            .map(|o| {
                (
                    cuts[o.cut].shape.clone(),
                    o.line.shape.layer.clone(),
                    vertical(&o.line.shape),
                )
            })
            .collect();
        let in_outcomes: HashSet<EndKey> = outcomes
            .iter()
            .map(|o| {
                (
                    cuts[o.cut].shape.clone(),
                    o.line.shape.layer.clone(),
                    vertical(&o.line.shape),
                )
            })
            .collect();
        for &number in ordered {
            ensure_read(number, &mut read_cache, candidates)?;
            let cut = &cuts[number];
            let mut cut_missing = false;
            for (found_line, _) in &read_cache[&number] {
                let k = (
                    cut.shape.clone(),
                    found_line.shape.layer.clone(),
                    vertical(&found_line.shape),
                );
                if !present.contains(&k) {
                    cut_missing = true;
                    if !in_outcomes.contains(&k) {
                        has_missing_end = true;
                    }
                }
            }
            if cut_missing {
                unjudged_cuts.push(number);
            }
        }
    }
    Ok(Surviving {
        kept,
        by_net,
        near: surviving_near,
        unjudged: unjudged_cuts,
        has_missing_end,
    })
}

/// `outcomes` without each pad, its fills with it, that the finished
/// drawing leaves in a notch, a gap or a corner meeting of its net's metal
/// that `Layout.finish` refuses, with the pads tied to it, again until none
/// does; then, where no notch is left, those that stand within a MIM
/// capacitor's space of its bottom plate as its decks grow it, or grow it
/// within the space of other metal (the old relaxed_rules.py's
/// `_withdrawn_notches`).
#[allow(clippy::too_many_arguments)]
fn withdrawn_notches<E>(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    outcomes: Vec<EndPad>,
    cuts: &[Scoped],
    obstacles: &[Scoped],
    images: &HashMap<String, String>,
    matched_groups: &[Vec<HashSet<String>>],
) -> Result<Vec<EndPad>, Stop<E>> {
    let mut result = outcomes;
    let axes = stated_axes(&room.bbox, images);
    // Each round withdraws a pad, or ends.
    for _ in 0..=result.len() {
        // The pads and fills, each once, in the order met, with the
        // outcomes that drew them.
        let mut order: Vec<Kept> = Vec::new();
        let mut owners: HashMap<Kept, Vec<usize>> = HashMap::new();
        for (i, outcome) in result.iter().enumerate() {
            if let Some(pad) = &outcome.pad {
                for shape in std::iter::once(&pad.shape).chain(&outcome.fills) {
                    let entry = owners.entry(shape.clone()).or_default();
                    if entry.is_empty() {
                        order.push(shape.clone());
                    }
                    entry.push(i);
                }
            }
        }
        let mut on_net: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for (k, shape) in order.iter().enumerate() {
            on_net
                .entry((shape.layer.clone(), shape.net.clone()))
                .or_default()
                .push(k);
        }
        let layers: HashSet<&str> = order.iter().map(|s| s.layer.as_str()).collect();
        let drawing: Vec<&Kept> = obstacles
            .iter()
            .map(|s| &s.shape)
            .filter(|s| layers.contains(s.layer.as_str()))
            .chain(&order)
            .collect();
        let shapes: Vec<spacing::Shape<'_>> = drawing
            .iter()
            .map(|s| spacing::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let mut among = |layer: &str, net: &str| -> Result<bool, Infallible> {
            Ok(on_net.contains_key(&(layer.to_string(), net.to_string())))
        };
        let sites =
            connectivity::notch_sites(&shapes, tech, Some(&mut among)).map_err(Stop::Notches)?;
        let mut notched: BTreeSet<usize> = BTreeSet::new();
        for site in &sites {
            if let Some((a, b)) = site.shapes {
                for k in [a, b] {
                    if let Some(found) = owners.get(drawing[k]) {
                        notched.extend(found);
                    }
                }
            }
            if let Some((first, second)) = site.points {
                let key = (site.layer.to_string(), site.net.to_string());
                for (x, y) in [first, second] {
                    for &k in on_net.get(&key).map_or(&[][..], Vec::as_slice) {
                        let r = &order[k].rect;
                        if r.x0 <= x && x <= r.x1 && r.y0 <= y && y <= r.y1 {
                            notched.extend(&owners[&order[k]]);
                        }
                    }
                }
            }
        }
        let mut why = UNCOVERED_NOTCH;
        if notched.is_empty() {
            let metals: Vec<Metal<'_>> = order.iter().map(Kept::metal).collect();
            for k in plate_breaks(room_tech, room, &metals)? {
                notched.extend(&owners[&order[k]]);
            }
            why = PLATE_SPACE;
        }
        if notched.is_empty() {
            let metals: Vec<Metal<'_>> = order.iter().map(Kept::metal).collect();
            for k in wide_stub_breaks(room_tech, room, &metals)? {
                notched.extend(&owners[&order[k]]);
            }
            why = WIDE_STUB_SPACE;
        }
        if notched.is_empty() {
            break;
        }
        for i in tied_pads(&result, cuts, &notched, &axes, images, matched_groups)? {
            let outcome = &result[i];
            result[i] = EndPad {
                cut: outcome.cut,
                line: outcome.line.clone(),
                pad: None,
                why: why.into(),
                fills: Vec::new(),
            };
        }
    }
    Ok(result)
}

/// The outcomes, by number, whose pads go with those of `seeds`: the
/// closure of `seeds` under a pad's mirror image about each of `axes`, its
/// net's image's cut there, and the pads on its line's layer of each net
/// of a matched group of its net's (the old relaxed_rules.py's `_tied_pads`).
fn tied_pads(
    outcomes: &[EndPad],
    cuts: &[Scoped],
    seeds: &BTreeSet<usize>,
    axes: &[Mirror],
    images: &HashMap<String, String>,
    matched_groups: &[Vec<HashSet<String>>],
) -> Result<BTreeSet<usize>, Failure> {
    let mut at: HashMap<(&str, &str, Rect), Vec<usize>> = HashMap::new();
    let mut on_layer: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (i, outcome) in outcomes.iter().enumerate() {
        if outcome.pad.is_some() {
            let cut = &cuts[outcome.cut].shape;
            at.entry((&cut.net, &cut.layer, cut.rect))
                .or_default()
                .push(i);
            on_layer
                .entry((&cut.net, &outcome.line.shape.layer))
                .or_default()
                .push(i);
        }
    }
    // The matched groups that hold each net, by their places, each once.
    let mut groups_of: HashMap<&str, Vec<usize>> = HashMap::new();
    for (g, group) in matched_groups.iter().enumerate() {
        for net in group.iter().flatten() {
            let held = groups_of.entry(net.as_str()).or_default();
            if held.last() != Some(&g) {
                held.push(g);
            }
        }
    }
    // A group's pads on a layer, which every pad on that layer of a net of
    // the group ties, are looked up once a traversal: after the first,
    // they are all tied already (commit 3005a3253).
    let mut expanded: HashSet<(usize, &str)> = HashSet::new();
    let mut tied = seeds.clone();
    let mut todo: Vec<usize> = tied.iter().copied().collect();
    while let Some(i) = todo.pop() {
        let cut = &cuts[outcomes[i].cut].shape;
        let layer = outcomes[i].line.shape.layer.as_str();
        let image = images.get(&cut.net).unwrap_or(&cut.net);
        let mut found: Vec<usize> = Vec::new();
        for &(axis, center) in axes {
            let reflected = mirror(&cut.rect, axis, center)?;
            if let Some(js) = at.get(&(image.as_str(), cut.layer.as_str(), reflected)) {
                found.extend(js);
            }
        }
        for &g in groups_of.get(cut.net.as_str()).into_iter().flatten() {
            if !expanded.insert((g, layer)) {
                continue;
            }
            for net in matched_groups[g].iter().flatten() {
                #[cfg(test)]
                TIES.with(|ties| ties.set(ties.get() + 1));
                if let Some(js) = on_layer.get(&(net.as_str(), layer)) {
                    found.extend(js);
                }
            }
        }
        for j in found {
            if tied.insert(j) {
                todo.push(j);
            }
        }
    }
    Ok(tied)
}

/// A finding of the finished cell's relaxed enclosures check: the cut on the
/// metal's layer, the relaxed ends' figure, the enclosure that its nearer ends
/// reach, and what explains it (`Explained`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub line: Kept,
    pub target: i64,
    pub drawn: i128,
    pub explained: Explained,
}

/// Why the findings stopped: as `Stop`, or a landing on a metal whose
/// relaxed figure the rules don't give, which Python asserted.
#[derive(Debug)]
pub enum Unread<E> {
    Stop(Stop<E>),
    NoFigure,
}

impl<E> From<Failure> for Unread<E> {
    fn from(failure: Failure) -> Unread<E> {
        Unread::Stop(Stop::Room(failure))
    }
}

impl<E> From<Stop<E>> for Unread<E> {
    fn from(stop: Stop<E>) -> Unread<E> {
        Unread::Stop(stop)
    }
}

/// G13's check of the finished cell's relaxed enclosures, apart from the
/// pass (the old relaxed_rules.py's `enclosure_findings`): each of `cuts`' landings,
/// as `candidates` reads them among `finished`, in `_in_order`'s order,
/// whose enclosure falls short of the relaxed figure, with room for the pad
/// that relaxes it alone, with what explains it: a statement, or why the
/// pass (`outcomes`, each the cut, its line's layer and why) left it.
#[allow(clippy::too_many_arguments)]
pub fn enclosure_findings<E>(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    cuts: &[Scoped],
    finished: &[Scoped],
    outcomes: &[(Kept, String, String)],
    statements: &[Relaxation],
    candidates: &mut dyn Candidates<E>,
) -> Result<Vec<Finding>, Unread<E>> {
    let near = index_of(finished.iter().map(|f| &f.shape));
    let mut joined = joined_of(tech, finished.iter().map(|f| &f.shape));
    let by_net = Nets::of(finished);
    let mut why: HashMap<(&Kept, &str), &str> = HashMap::new();
    for (cut, layer, reason) in outcomes {
        if !reason.is_empty() {
            why.insert((cut, layer), reason);
        }
    }
    let mut ordered: Vec<usize> = (0..cuts.len()).collect();
    ordered.sort_by(|&a, &b| key_order(&cuts[a].shape, &cuts[b].shape));
    let mut result = Vec::new();
    for number in ordered {
        let cut = &cuts[number];
        let shapes = by_net.get(&cut.shape.net);
        let cut_view = relaxed_room::view_under(tech, &cut.shape.rect, &near)?;
        let cut_tech = cut_view.as_ref().unwrap_or(tech);
        for (line, pad) in candidates.read(cut_tech, number, cut, shapes)? {
            let pad = pad.shape;
            if !relaxed_fill::pad_blocker_with_origin(
                room_tech,
                room,
                line.shape.rect,
                pad.metal(),
                &near,
            )?
            .is_empty()
                || checked_site_blocks(room, &cut.shape, &pad)
                || near_plate(room_tech, room, &pad.layer, &[pad.rect], &near)?
                || near_wide_stub(room_tech, room, pad.metal(), &[pad.rect], &near)?
            {
                continue;
            }
            let (fills, refused) = notch_fill(
                room_tech,
                room,
                std::slice::from_ref(&pad),
                &near,
                &mut joined,
            )?;
            if !refused.is_empty()
                || fills
                    .iter()
                    .any(|f| checked_site_blocks(room, &cut.shape, f))
                || on_pin(room, &[pad.metal()])
            {
                continue;
            }
            let Some(relaxed) = cut_tech
                .relaxed_enclosure(&line.shape.layer, &cut.shape.layer)
                .map_err(Failure::from)?
            else {
                return Err(Unread::NoFigure);
            };
            let (c, r) = (&cut.shape.rect, &line.shape.rect);
            let d = |a: i64, b: i64| i128::from(a) - i128::from(b);
            let drawn = d(c.x0, r.x0)
                .min(d(r.x1, c.x1))
                .max(d(c.y0, r.y0).min(d(r.y1, c.y1)));
            let target = Kept {
                layer: line.shape.layer.clone(),
                rect: cut.shape.rect,
                net: cut.shape.net.clone(),
                relaxed_strip: false,
            };
            let statement = statements.iter().find(|s| {
                (s.nets.is_empty() || s.nets.contains(&cut.shape.net))
                    && (s.layers.is_empty() || s.layers.contains(&line.shape.layer))
                    && cut.scope.is_empty()
                    && line.scope.is_empty()
            });
            let explained = match statement {
                Some(s) if !s.why.is_empty() => Explained::Stated(s.why.clone()),
                _ => match why.get(&(&cut.shape, line.shape.layer.as_str())) {
                    Some(reason) => Explained::Outcome((*reason).to_string()),
                    None => Explained::Unexplained,
                },
            };
            result.push(Finding {
                line: target,
                target: relaxed.ends,
                drawn,
                explained,
            });
        }
    }
    Ok(result)
}

#[cfg(test)]
#[path = "relaxed_pads_tests.rs"]
mod tests;
