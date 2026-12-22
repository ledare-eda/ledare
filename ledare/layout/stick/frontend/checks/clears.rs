// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of `keep_clear` ([`Checker::clear`]): that the bound relations
//! prove every column, wire and strap of another net clear of the cleared
//! rows' ends.

use std::collections::BTreeSet;

use crate::document::Span;
use crate::order::{self, Extent, Kind, Order, Place, Spot};
use crate::variant::*;

use super::index::Index;
use super::{Checker, all_straps, all_symmetry};

/// What the bound relations prove of a free end's side of a cleared row
/// ([`Checker::free_end`]).
#[derive(Default)]
struct FreeEnd {
    /// Whether they prove it left of the row.
    left: bool,
    /// Whether they prove it right of it.
    right: bool,
    /// The places that its images' proofs compare, which may be involved.
    places: Vec<Place>,
    /// Each image that places it, in the diagram's words.
    images: Vec<String>,
}

/// What a `keep_clear` clears.
struct Cleared {
    /// Its frame.
    frame: usize,
    /// The places of its first line and its last among the frame's lines.
    top: usize,
    bottom: usize,
    /// Its lines, from the first band's own tracks above to the last's
    /// below.
    lines: Vec<Id>,
    /// The nets that its rows and rails name, whose metal may stand there.
    allowed: BTreeSet<String>,
    /// Its rows of transistors.
    rows: Vec<Id>,
    /// The places of its rows' ends.
    ends: Vec<(Place, Place)>,
    /// The bound relations alone, by which what stands within a row for
    /// certain is judged, as the list's place of what `columns` binds to
    /// nothing proves nothing of where it stands: such a thing is refused as
    /// unproven, not as within.
    bound: Order,
}

impl Cleared {
    /// Whether a wire or a strap of `extent` stands within a row for
    /// certain: it runs over the row's ends, or one of its sets stands wholly
    /// within them. Strictly within: a set's place equals a row's end only
    /// where one `left_end` or `right_end` names both bands, which doesn't
    /// order their ends ("Row ends"), so the set's band may be the wider.
    fn holds(&self, extent: &Extent) -> bool {
        let b = &self.bound;
        self.ends.iter().any(|&(l, r)| {
            (extent.runs(b) && extent.starts_left_of(b, r) && extent.ends_right_of(b, l))
                || extent.sets.iter().any(|set| order::inside(b, set, l, r))
        })
    }

    /// Whether a strap of `extent` is to be proven clear of a row, as an
    /// involved place takes part, and isn't.
    fn leaves_unproven(&self, order: &Order, extent: &Extent) -> bool {
        self.ends.iter().any(|&(l, r)| {
            order.any_involved(extent.places().chain([l, r]))
                && !order::proven_disjoint(order, extent, l, r)
        })
    }
}

/// The band of a band's end, or `None` for another place.
fn band_of(place: Place) -> Option<Id> {
    match place.kind {
        Kind::Left(band) | Kind::Right(band) => Some(band),
        _ => None,
    }
}

/// A route's columns and bands, from its joins, each a column (`Ok`) or a
/// band (`Err`), with `rows`, a `keep_clear`'s rows, among the bands: what a
/// refusal of it names.
fn route_things(joins: impl Iterator<Item = Result<Id, Id>>, rows: &[Id]) -> (Vec<Id>, Vec<Id>) {
    let mut columns = Vec::new();
    let mut bands: Vec<Id> = rows.to_vec();
    for join in joins {
        match join {
            Ok(column) => columns.push(column),
            Err(band) => {
                if !bands.contains(&band) {
                    bands.push(band);
                }
            }
        }
    }
    (columns, bands)
}

impl<'a> Checker<'a> {
    /// What leaves `columns` and `bands` ordered by the bound relations
    /// alone, in the diagram's words: each column of `columns` that is
    /// unordered against a band, and each column unordered against a band
    /// of `bands`, "`l` is unordered against `tail`", joined by "and".
    fn released_words(&self, columns: &[Id], bands: &[Id]) -> String {
        let mut pairs: BTreeSet<(Id, Id)> = BTreeSet::new();
        for (i, thing) in self.v.things.iter().enumerate() {
            let Def::Column(c) = &thing.def else {
                continue;
            };
            let id = Id(i as u32);
            for &band in &c.unordered {
                if columns.contains(&id) || bands.contains(&band) {
                    pairs.insert((id, band));
                }
            }
        }
        let words: Vec<String> = pairs
            .iter()
            .map(|&(c, b)| format!("{} is unordered against {}", self.name(c), self.name(b)))
            .collect();
        words.join(" and ")
    }

    /// Why a `keep_clear` refuses wire `id`, whose extent is `extent`, on its
    /// lines, against the cleared rows whose ends are `ends`, `rows` among
    /// them, as a safety check, involved or not: `None` where the bound
    /// relations prove it disjoint from each such row, its joins and its
    /// free ends together, each wholly left of the row's left end or wholly
    /// right of its right end. A free end stands where its images put it
    /// ([`Checker::free_end`]). The list's place of a column or a set, the
    /// wire's own or its free end's image, proves nothing of where it stands
    /// unless `columns` binds it against the row, and the free end's side
    /// proves nothing of its joins'.
    fn unproven_wire(
        &self,
        id: Id,
        extent: &Extent,
        ends: &[(Place, Place)],
        rows: &[Id],
    ) -> Option<String> {
        let o = &self.ix.order;
        let wire = self.v.wire(id);
        let joins: Vec<&Join> = wire.joins.iter().flat_map(Item::joins).collect();
        let mut sides = Vec::new();
        if matches!(joins.first(), Some(Join::End(_))) {
            sides.push(Half::Left);
        }
        if joins.len() > 1 && matches!(joins.last(), Some(Join::End(_))) {
            sides.push(Half::Right);
        }
        for &(l, r) in ends {
            let Some(row) = band_of(l) else {
                continue;
            };
            let free: Vec<FreeEnd> = sides
                .iter()
                .map(|&side| self.free_end(id, side, row))
                .collect();
            let places: Vec<Place> = extent
                .places()
                .chain([l, r])
                .chain(free.iter().flat_map(|f| f.places.iter().copied()))
                .collect();
            let involved = o.any_involved(places);
            let left = extent.proven_left_of(o, l) && free.iter().all(|f| f.left);
            let right = extent.proven_right_of(o, r) && free.iter().all(|f| f.right);
            if left || right {
                continue;
            }
            let joins_left = extent.proven_left_of(o, l);
            let joins_right = extent.proven_right_of(o, r);
            let free_left = !free.is_empty() && free.iter().all(|f| f.left);
            let free_right = !free.is_empty() && free.iter().all(|f| f.right);
            if (joins_left && free_right) || (joins_right && free_left) {
                // Its joins proven on one side and its free end on the
                // other: the wire runs across the row.
                let images: Vec<String> =
                    free.iter().flat_map(|f| f.images.iter().cloned()).collect();
                let (joins_side, free_side) = if joins_left {
                    ("left", "right")
                } else {
                    ("right", "left")
                };
                return Some(format!(
                    "this wire on {:?} runs across {}'s ends, which a `keep_clear` keeps clear of other \
                     nets and the lowering doesn't hold: its joins stand {joins_side} of them and \
                     its free end {free_side}, where its image puts it: {}",
                    wire.net,
                    self.name(row),
                    images.join(", and ")
                ));
            }
            if order::proven_disjoint(o, extent, l, r) {
                // Its joins are proven clear, and a free end isn't.
                let images: Vec<String> =
                    free.iter().flat_map(|f| f.images.iter().cloned()).collect();
                let images = if images.is_empty() {
                    "no symmetry statement gives it an image that a column places".to_string()
                } else {
                    images.join(", and ")
                };
                return Some(format!(
                    "this wire on {:?} has its joins proven clear of {}'s ends, which a `keep_clear` \
                     keeps clear of other nets and the lowering doesn't hold, but not its free end, \
                     which stands where its image puts it: {images}",
                    wire.net,
                    self.name(row)
                ));
            }
            if !involved && sides.is_empty() {
                return Some(self.unbound_route("wire", &wire.net, &[row]));
            }
            if !involved {
                let images: Vec<String> =
                    free.iter().flat_map(|f| f.images.iter().cloned()).collect();
                let images = if images.is_empty() {
                    "no symmetry statement gives it an image that a column places".to_string()
                } else {
                    images.join(", and ")
                };
                let side = if free.iter().all(|f| f.left) {
                    Some(("left", "written before the row's left end"))
                } else if free.iter().all(|f| f.right) {
                    Some(("right", "written after the row's right end"))
                } else {
                    None
                };
                // Its free ends proven on one side, its joins not: what
                // they need is a bound of their own there.
                if let Some((side, written)) = side {
                    let named: Vec<String> = joins
                        .iter()
                        .filter_map(|j| match j {
                            Join::Via(via) => Some(self.name(self.v.via(*via).column)),
                            Join::Contacts(c) => {
                                Some(format!("the contacts of {}", self.name(c.of.band)))
                            }
                            Join::Gate(g) => {
                                Some(format!("the gate straps of {}", self.name(g.of.band)))
                            }
                            Join::End(_) => None,
                        })
                        .collect();
                    return Some(format!(
                        "this wire on {:?} has its free end proven {side} of {}'s ends, which a \
                         `keep_clear` keeps clear of other nets and the lowering doesn't hold, but not \
                         its joins, {}, which the bound relations don't stand {side} of them with \
                         it; the free end stands where its image puts it: {images}. Bound the \
                         joins on that side: a column {written} and run across it, or a set of a \
                         row whose ends `columns` writes there",
                        wire.net,
                        self.name(row),
                        named.join(", ")
                    ));
                }
                return Some(format!(
                    "this wire on {:?} has a free end that the bound relations don't prove on one \
                     side of {}'s ends with the rest of the wire, which a `keep_clear` keeps clear of \
                     other nets and the lowering doesn't hold; the free end stands where its image \
                     puts it: {images}. Bound its image column against the row: write it outside \
                     the row's ends and run it across them, so that `columns` orders it there",
                    wire.net,
                    self.name(row)
                ));
            }
            let (columns, bands) = route_things(
                joins.iter().filter_map(|j| match j {
                    Join::Via(via) => Some(Ok(self.v.via(*via).column)),
                    Join::Contacts(c) => Some(Err(c.of.band)),
                    Join::Gate(g) => Some(Err(g.of.band)),
                    Join::End(_) => None,
                }),
                rows,
            );
            return Some(self.unproven_route("wire", &wire.net, &columns, &bands));
        }
        None
    }

    /// What the bound relations prove of where wire `wire`'s free end at
    /// its `side` stands against `row`. A symmetry statement holds a free
    /// end at T(image), its transform of the image that it gives the end, a
    /// column of the image track that it doesn't pair (stick_format.md,
    /// "Symmetry"); the order knows places as written, so it proves where
    /// T(image) stands against the row only where T maps the row onto
    /// itself across x:
    ///
    /// - a `mirror_y` keeps x, so the free end stands left of the row where
    ///   the image column does;
    /// - a `mirror_x`, or a `half_turn` about the frame's own axis that
    ///   pairs the row with itself, mirrors x about the axis, about which
    ///   the row's ends are each other's images, so the free end stands left
    ///   of the row where the image column stands right of it;
    /// - anything else proves nothing: a `half_turn` about two sets, which
    ///   may turn off the axis, or one that pairs the row with another,
    ///   whose width may differ, or with none.
    ///
    /// Any one statement's proof holds: the expansion writes each existing
    /// statement's correspondence, the free end's pair with its image among
    /// them, or refuses the diagram, and the lowering holds every pair of
    /// every correspondence as a hard constraint, refusing a layout where it
    /// can't (the expansion's `correspond`, the lowering's
    /// `graph_rows::correspondences`), so the
    /// free end stands at each statement's transform of its image at once.
    ///
    /// Whatever the statement's lines cover, the image column is a place
    /// that the proof compares, and so may make the judgement involved.
    /// An image that is another free end proves nothing.
    fn free_end(&self, wire: Id, side: Half, row: Id) -> FreeEnd {
        let o = &self.ix.order;
        let mut found = FreeEnd::default();
        let end = crate::variant::Place::End(wire, side);
        let Some((l, r)) = self.ix.ends_places(row) else {
            return found;
        };
        for (_, s) in all_symmetry(self.v) {
            for (a, b) in &s.judged.images {
                let image = if a.place == end {
                    b
                } else if b.place == end {
                    a
                } else {
                    continue;
                };
                let crate::variant::Place::Column(c) = image.place else {
                    let what = match image.place {
                        crate::variant::Place::End(other, half) => {
                            let w = self.v.wire(other);
                            let side = if half == Half::Left { "left" } else { "right" };
                            format!(
                                "the free end at the {side} of the wire on {:?} on {}",
                                w.net,
                                self.name(w.track)
                            )
                        }
                        _ => "no column".to_string(),
                    };
                    found.images.push(format!(
                        "under `{}` its image is {what}, which places it nowhere",
                        s.text
                    ));
                    continue;
                };
                let Some(at) = self.ix.column_place(c) else {
                    continue;
                };
                found.places.extend([at, l, r]);
                let own_image = s.judged.lines.iter().any(|&(x, y)| x == row && y == row);
                let (left, right) = match s.kind {
                    SymmetryKind::MirrorY => (o.forced(at, l), o.forced(r, at)),
                    SymmetryKind::MirrorX => (o.forced(r, at), o.forced(at, l)),
                    SymmetryKind::HalfTurn if s.about.is_none() && own_image => {
                        (o.forced(r, at), o.forced(at, l))
                    }
                    SymmetryKind::HalfTurn => {
                        let partner = s.judged.lines.iter().find_map(|&(x, y)| {
                            if x == row {
                                Some(y)
                            } else if y == row {
                                Some(x)
                            } else {
                                None
                            }
                        });
                        let why = if s.about.is_some() {
                            "it turns about two sets, which may stand off the frame's axis"
                                .to_string()
                        } else if let Some(other) = partner {
                            format!(
                                "it pairs {} with {}, whose width may differ",
                                self.name(row),
                                self.name(other)
                            )
                        } else {
                            format!(
                                "its lines don't take {}, which it so pairs with no row",
                                self.name(row)
                            )
                        };
                        found.images.push(format!(
                            "under `{}` it stands at the mirror place of {}, which proves nothing \
                             of its side of {}, as {why}",
                            s.text,
                            self.name(c),
                            self.name(row)
                        ));
                        continue;
                    }
                };
                found.left |= left;
                found.right |= right;
                if left || right {
                    // The image column's side, and the free end's, which a
                    // mirror_y keeps and the others swap.
                    let end = if left { "left" } else { "right" };
                    let image = match (s.kind == SymmetryKind::MirrorY, left) {
                        (true, _) => end,
                        (false, true) => "right",
                        (false, false) => "left",
                    };
                    found.images.push(format!(
                        "under `{}` it stands at the mirror place of {}, which the bound \
                         relations stand {image} of {}'s ends, so that the free end stands {end} \
                         of them",
                        s.text,
                        self.name(c),
                        self.name(row)
                    ));
                    continue;
                }
                let side = if s.kind == SymmetryKind::MirrorY {
                    "on the side of the wire's joins"
                } else {
                    "on the side opposite the wire's joins"
                };
                found.images.push(format!(
                    "under `{}` it stands at the mirror place of {}, which the bound relations \
                     would have to stand outside {}'s ends, {side}",
                    s.text,
                    self.name(c),
                    self.name(row)
                ));
            }
        }
        found
    }

    /// Why a `keep_clear` refuses a wire on its lines that nothing involves, of
    /// no free end, which the bound relations don't prove clear of `rows`.
    fn unbound_route(&self, what: &str, net: &str, rows: &[Id]) -> String {
        format!(
            "this {what} on {net:?} isn't proven outside the ends of {}, which a `keep_clear` keeps \
             clear of other nets and the lowering doesn't hold: the written order relates its \
             joins to the rows' ends only through what `columns` binds. Bound its joins on one \
             side of each row: a column written outside its ends and run across it, or a set of \
             a row whose ends `columns` writes there",
            self.names(rows)
        )
    }

    /// Why a `keep_clear` refuses a wire or a strap on its lines that the order
    /// allows within the rows' ends but doesn't stand there for certain:
    /// the columns and bands of its joins, and the cleared rows, that a
    /// column's `unordered` leaves ordered by the bound relations alone.
    fn unproven_route(&self, what: &str, net: &str, columns: &[Id], bands: &[Id]) -> String {
        format!(
            "this {what} on {net:?} isn't proven clear of the rows' ends over the bands that a \
             `keep_clear` keeps clear of other nets, which the lowering doesn't hold: {}, so the \
             written order relates its joins to the rows' ends only through what `columns` \
             binds; stand a column that it joins on its side of the rows, written outside their \
             ends and run across them, so that `columns` orders it against their ends, or don't \
             free the column there",
            self.released_words(columns, bands)
        )
    }

    /// `keep_clear(first, through = last)`: every column, wire and strap of a net that no
    /// row or rail among them names is proven clear of the rows among them.
    ///
    /// `keep_clear` is a safety check ([`order`]): the lowering holds no
    /// `keep_clear`, so where a column's `unordered` involves a place that it
    /// compares, a column, wire or strap is accepted against a cleared
    /// row only where the bound relations prove it disjoint from the
    /// row, wholly left of its left end or wholly right of its right end,
    /// every link of the proof a bound relation. So too every column and
    /// wire, involved or not: the list's place of a column or a set, or
    /// of a free end's image column, proves nothing of where it stands
    /// unless `columns` binds it, nor does a free end's side prove its
    /// joins'. A strap side by side that nothing involves is read by the
    /// list, refused where it stands within the row for certain: none of
    /// another net stands on the cleared lines, each of whose rows and
    /// rails names its nets as allowed, a strap standing on its own net's.
    /// A strap one above the other crosses every line between its bands,
    /// and takes the bound order's proof against each cleared row there.
    /// What stands within a row for certain is judged by the bound
    /// relations alone.
    pub(super) fn clear(&mut self, first: Id, last: Id, range: Span) {
        let Some(cleared) = self.cleared(first, last, range) else {
            return;
        };
        self.clear_of_columns(&cleared);
        self.clear_of_wires(&cleared);
        for strap in all_straps(self.v) {
            if cleared.allowed.contains(&strap.net) {
                continue;
            }
            if Index::vertical(strap) {
                self.clear_of_upright_strap(&cleared, strap);
            } else if !self.clear_of_frames_strap(&cleared, strap) {
                self.clear_of_level_strap(&cleared, strap);
            }
        }
    }

    /// What `keep_clear(first, through = last)` clears; `None` where its bands are of two
    /// frames, its last stands above its first, or no row of transistors is
    /// among them. A passive row or a row of cells among them is refused,
    /// and the rest is checked all the same.
    fn cleared(&mut self, first: Id, last: Id, range: Span) -> Option<Cleared> {
        let (Some((ff, fa)), Some((lf, la))) = (self.ix.height(first), self.ix.height(last)) else {
            return None;
        };
        if ff != lf {
            self.fail(range, "a `keep_clear`'s bands are of one frame");
            return None;
        }
        if fa > la {
            self.fail(range, "a `keep_clear`'s last band stands above its first");
            return None;
        }
        // From the first band's own tracks above to the last's below.
        let lines = &self.ix.lines[ff];
        let mut top = fa;
        while top > 0
            && matches!(&self.v.thing(lines[top - 1]).def, Def::Track(t) if t.row == Some((first, Side::Up)))
        {
            top -= 1;
        }
        let mut bottom = la;
        while bottom + 1 < lines.len()
            && matches!(&self.v.thing(lines[bottom + 1]).def, Def::Track(t) if t.row == Some((last, Side::Down)))
        {
            bottom += 1;
        }
        let range_lines: Vec<Id> = lines[top..=bottom].to_vec();
        let mut allowed: BTreeSet<String> = BTreeSet::new();
        let mut rows = Vec::new();
        for &line in &range_lines {
            match &self.v.thing(line).def {
                Def::Row(row) => {
                    rows.push(line);
                    for device in row.pattern.devices() {
                        if let Some(d) = self.facts.devices.get(device) {
                            allowed.extend(d.nets().into_iter().map(String::from));
                        }
                    }
                }
                Def::Rail(rail) => {
                    allowed.insert(rail.net.clone());
                }
                Def::Resistors(_)
                | Def::Capacitors(_)
                | Def::CapacitorUnits(_)
                | Def::Diodes(_) => {
                    self.fail(
                        range,
                        format!(
                            "{} is a passive row, which a `keep_clear` keeps none of",
                            self.name(line)
                        ),
                    );
                }
                Def::Cells(_) => {
                    self.fail(
                        range,
                        format!(
                            "{} is a row of cells, which a `keep_clear` keeps none of",
                            self.name(line)
                        ),
                    );
                }
                _ => {}
            }
        }
        if rows.is_empty() {
            self.fail(
                range,
                "a `keep_clear` keeps a row of transistors clear, and names none",
            );
            return None;
        }
        let ends = rows
            .iter()
            .filter_map(|&r| self.ix.ends_places(r))
            .collect();
        Some(Cleared {
            frame: ff,
            top,
            bottom,
            lines: range_lines,
            allowed,
            rows,
            ends,
            bound: self.ix.order.bound_only(),
        })
    }

    /// Checks the columns over the cleared lines. A column of another net
    /// that is unordered against one of the rows may stand over it, which no
    /// written order keeps it from: the lowering holds no `keep_clear`, whose
    /// rows the written orders keep other nets out of (stick_format.md,
    /// "Each variant checks", "Clears").
    fn clear_of_columns(&mut self, cleared: &Cleared) {
        for (&column, &x) in &self.ix.column {
            if x.0 != cleared.frame {
                continue;
            }
            let c = self.v.column(column);
            let net = &c.net;
            if cleared.allowed.contains(net) {
                continue;
            }
            if let Some(&row) = cleared.rows.iter().find(|r| c.unordered.contains(r)) {
                self.fail(
                    self.v.thing(column).range,
                    format!(
                        "{} on {net:?} is unordered against {}, which a `keep_clear` keeps clear of \
                         other nets, so nothing keeps it off the row: write its side of the row",
                        self.name(column),
                        self.name(row)
                    ),
                );
                continue;
            }
            let crosses = self.ix.reaches_interval(column, &cleared.lines);
            let Some(at) = self.ix.column_place(column) else {
                continue;
            };
            if !crosses {
                continue;
            }
            if let Some(message) = self.unproven_column(cleared, column, at) {
                self.fail(self.v.thing(column).range, message);
            }
        }
    }

    /// Why a `keep_clear` refuses `column`, which stands at `at` and crosses the
    /// cleared lines; `None` where it is outside each row: left of its left
    /// end or right of its right end, proven by the bound relations, as the
    /// list's place of a column that `columns` doesn't bind against the row
    /// proves nothing of where it stands.
    fn unproven_column(&self, cleared: &Cleared, column: Id, at: Place) -> Option<String> {
        let o = &self.ix.order;
        let net = &self.v.column(column).net;
        let unproven: Vec<(Place, Place)> = cleared
            .ends
            .iter()
            .copied()
            .filter(|&(l, r)| !(o.forced(at, l) || o.forced(r, at)))
            .collect();
        if unproven.is_empty() {
            return None;
        }
        let certain = unproven
            .iter()
            .any(|&(l, r)| o.forced(l, at) && o.forced(at, r));
        if certain {
            return Some(format!(
                "{} on {net:?} stands within the rows' ends over the bands that a `keep_clear` \
                 keeps clear of other nets",
                self.name(column)
            ));
        }
        let bands: Vec<Id> = unproven.iter().filter_map(|(l, _)| band_of(*l)).collect();
        let released = self.released_words(&[column], &bands);
        Some(if released.is_empty() {
            format!(
                "{} on {net:?} isn't proven outside the ends of {}, which a `keep_clear` keeps \
                 clear of other nets, and which the lowering doesn't hold: `columns` \
                 binds a column against a row only where it reaches the row's height, so \
                 its place in the list proves nothing of where it stands; run the column \
                 across the row, so that `columns` orders it against the row's ends",
                self.name(column),
                self.names(&bands)
            )
        } else {
            format!(
                "{} on {net:?} isn't proven outside the ends of {}, which a `keep_clear` keeps \
                 clear of other nets, and which the lowering doesn't hold: {}, so the \
                 written order relates them only through what `columns` binds; run the \
                 column across the row, so that `columns` orders it against the row's \
                 ends, or write its side of the row and don't free it there",
                self.name(column),
                self.names(&bands),
                released
            )
        })
    }

    /// Checks the wires on the cleared lines.
    fn clear_of_wires(&mut self, cleared: &Cleared) {
        for &line in &cleared.lines {
            let Def::Track(track) = &self.v.thing(line).def else {
                continue;
            };
            for &wire_id in &track.wires {
                let wire = self.v.wire(wire_id);
                if cleared.allowed.contains(&wire.net) {
                    continue;
                }
                let extent = self.ix.wire_extent(wire, cleared.frame);
                if cleared.holds(&extent) {
                    self.fail(
                        self.v.thing(wire_id).range,
                        format!(
                            "this wire on {:?} runs within the rows' ends over the bands that a \
                             `keep_clear` keeps clear of other nets",
                            wire.net
                        ),
                    );
                } else if let Some(message) =
                    self.unproven_wire(wire_id, &extent, &cleared.ends, &cleared.rows)
                {
                    self.fail(self.v.thing(wire_id).range, message);
                }
            }
        }
    }

    /// Checks a strap one above the other: it runs across every line
    /// between its bands, which a cleared row among them doesn't keep it
    /// off.
    fn clear_of_upright_strap(&mut self, cleared: &Cleared, strap: &Strap) {
        let places: Vec<(usize, usize)> = strap
            .joins
            .iter()
            .flat_map(Item::joins)
            .filter_map(|j| match j {
                StrapJoin::Contacts(c) => self.ix.height(c.of.band),
                StrapJoin::Gate(g) => self.ix.height(g.of.band),
                _ => None,
            })
            .collect();
        let (Some(lo), Some(hi)) = (
            places.iter().map(|p| p.1).min(),
            places.iter().map(|p| p.1).max(),
        ) else {
            return;
        };
        if places.iter().any(|p| p.0 != cleared.frame) || hi < cleared.top || lo > cleared.bottom {
            return;
        }
        let extent = self.strap_extent(strap);
        let unproven: Vec<Id> = cleared
            .ends
            .iter()
            .filter(|&&(l, r)| !order::proven_disjoint(&self.ix.order, &extent, l, r))
            .filter_map(|&(l, _)| band_of(l))
            .collect();
        if !unproven.is_empty() {
            self.fail(
                strap.range,
                format!(
                    "this strap on {:?} joins its contacts one above the other across \
                     the lines of {}, which a `keep_clear` keeps clear of other nets and the \
                     lowering doesn't hold, and the bound relations don't prove it clear \
                     of their ends: stand its contacts' rows wholly beside the cleared \
                     rows, by a column that `columns` binds between them, or route it \
                     beside them",
                    strap.net,
                    self.names(&unproven)
                ),
            );
        }
    }

    /// Checks a strap side by side that runs from frame to frame, to the
    /// cleared one or past it: at the height of its lines in the other
    /// frames, which nothing relates to this frame's lines, so one that
    /// passes the cleared frame, joining no line of it, may run over the
    /// cleared rows; one that joins a line of it stands at that line's
    /// height, outside the cleared lines, as a line among them would be of
    /// an allowed net. Whether this settles the strap: it doesn't settle one
    /// of one frame, which stands at its line's height, nor one between other
    /// frames that doesn't pass the cleared one, which reaches no cleared line.
    fn clear_of_frames_strap(&mut self, cleared: &Cleared, strap: &Strap) -> bool {
        let ff = cleared.frame;
        let frames: Vec<(usize, Option<Id>)> = strap
            .joins
            .iter()
            .flat_map(Item::joins)
            .filter_map(|j| match j {
                StrapJoin::Rail(Landing { rail, .. }) => {
                    self.ix.height(*rail).map(|(f, _)| (f, Some(*rail)))
                }
                StrapJoin::Contacts(c) => {
                    self.ix.height(c.of.band).map(|(f, _)| (f, Some(c.of.band)))
                }
                StrapJoin::Gate(g) => self.ix.height(g.of.band).map(|(f, _)| (f, Some(g.of.band))),
                StrapJoin::Via(via) => {
                    let column = self.v.via(*via).column;
                    self.ix.column.get(&column).map(|x| (x.0, None))
                }
            })
            .collect();
        let (Some(lo), Some(hi)) = (
            frames.iter().map(|f| f.0).min(),
            frames.iter().map(|f| f.0).max(),
        ) else {
            return true;
        };
        if lo == hi || ff < lo || hi < ff {
            return false;
        }
        let joins_here = frames.iter().any(|&(f, line)| f == ff && line.is_some());
        // Or where the bound order proves its whole run beside each
        // cleared row, as a column bound beside the row and a rail of
        // the next frame put it, whatever its height.
        let extent = self.strap_extent(strap);
        let beside = cleared
            .ends
            .iter()
            .all(|&(l, r)| order::proven_disjoint(&self.ix.order, &extent, l, r));
        if !joins_here && !beside {
            self.fail(
                strap.range,
                format!(
                    "this strap on {:?} runs side by side from frame to frame past the \
                     frame of {}, which a `keep_clear` keeps clear of other nets and the \
                     lowering doesn't hold, at the height of its lines in the other \
                     frames, which nothing relates to that frame's lines, and the bound \
                     relations don't stand it wholly beside them: join it to a line of \
                     that frame outside the cleared rows, whose height it then takes, or \
                     bound its joins on one side of the rows",
                    strap.net,
                    self.names(&cleared.rows)
                ),
            );
        }
        true
    }

    /// Checks a strap side by side that [`Self::clear_of_frames_strap`]
    /// doesn't settle, where it stands on a cleared line, as only one of the
    /// cleared frame does.
    fn clear_of_level_strap(&mut self, cleared: &Cleared, strap: &Strap) {
        let Some(line) = self.ix.strap_line(strap) else {
            return;
        };
        if !cleared.lines.contains(&line) {
            return;
        }
        let extent = self.strap_extent(strap);
        if cleared.holds(&extent) {
            self.fail(
                strap.range,
                format!(
                    "this strap on {:?} runs within the rows' ends over the bands that a \
                     `keep_clear` keeps clear of other nets",
                    strap.net
                ),
            );
        } else if cleared.leaves_unproven(&self.ix.order, &extent) {
            let (columns, bands) = route_things(
                strap.joins.iter().flat_map(Item::joins).map(|j| match j {
                    StrapJoin::Via(via) => Ok(self.v.via(*via).column),
                    StrapJoin::Rail(Landing { rail, .. }) => Err(*rail),
                    StrapJoin::Contacts(c) => Err(c.of.band),
                    StrapJoin::Gate(g) => Err(g.of.band),
                }),
                &cleared.rows,
            );
            self.fail(
                strap.range,
                self.unproven_route("strap", &strap.net, &columns, &bands),
            );
        }
    }

    /// Where the written order puts a strap side by side, as
    /// [`Index::wire_extent`] a wire: its columns, its contacts and gate
    /// straps, and its landing on a rail's end, the right end of a rail
    /// written first and the left of one written last.
    fn strap_extent(&self, strap: &Strap) -> Extent {
        let count = strap.joins.len();
        let items: Vec<Vec<Spot>> = strap
            .joins
            .iter()
            .enumerate()
            .map(|(i, item)| {
                item.joins()
                    .iter()
                    .filter_map(|join| {
                        let (band, rail) = match join {
                            StrapJoin::Via(via) => {
                                return self.ix.column_place(self.v.via(*via).column).map(Spot::At);
                            }
                            StrapJoin::Rail(Landing { rail, .. }) => (*rail, true),
                            StrapJoin::Contacts(c) => (c.of.band, false),
                            StrapJoin::Gate(g) => (g.of.band, false),
                        };
                        let (l, r) = self.ix.ends_places(band)?;
                        Some(match (rail, i) {
                            (true, 0) => Spot::At(r),
                            (true, i) if i + 1 == count => Spot::At(l),
                            _ => Spot::Within(l, r),
                        })
                    })
                    .collect()
            })
            .collect();
        Extent::of(&items)
    }
}
