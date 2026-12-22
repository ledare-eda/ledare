// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows of cells' pins that a whole statement pairs, reconciled over its
//! points ([`CellMatches`]): a row's own line and the tracks that its joins
//! stand on may each name the same two sets, and a pin holds one partner over
//! all of them.

use std::collections::{BTreeMap, BTreeSet};

use placed_rust_proto::ledare::rows::Contact;
use stick_frontend::Span;
use stick_frontend::variant::{Def, Half, Id, Line, Place, Point, Set, Symmetry};

use super::cell_pins::{CellPinCandidate, match_cell_pins};
use super::images::Mirror;
use super::sites::SymmetrySiteTable;
use super::{Expander, Made};

/// A pin that a statement gives no image: its contact, its net, what takes
/// it, and an optional reason (for stacked pins whose vertical centre is
/// unknown at expansion).
#[derive(Clone)]
pub(super) struct Lone {
    pub(super) contact: String,
    pub(super) net: String,
    pub(super) range: Span,
    pub(super) reason: &'static str,
}

/// The matches of a statement's rows of cells' pins: whole-row and
/// track-level ones, reconciled across the entire statement before anything
/// of them is written (`cell_pin_pairs`, the routing's pairs and
/// `Expanded.unpaired`):
///
/// 1. When a cell-set pair has filtered track joins and no unfiltered
///    join, the unrouted whole-row entry must not pull in unreferenced
///    default sites (only unrouted explicitly authored exports
///    participate).
/// 2. Across all entries of the statement, every cell pin may hold at most one
///    symmetry partner and cannot be simultaneously paired and unpaired.
pub(super) struct CellMatches {
    /// The match of each two images of the statement (`Judged::images`), in
    /// their order; `None` where they aren't both sets of rows of cells, or
    /// their joins give nothing to compare.
    entries: Vec<Option<CellMatch>>,
    /// Those of the exports that no join takes, of an entry whose joins take
    /// other pins of the same two rows.
    extra: Vec<CellMatch>,
    /// The pins that can't hold a partner anywhere in the statement: any that
    /// one of its points leaves unpaired, and the conflicting ones.
    invalid: BTreeSet<String>,
    /// The pins to which its points assign several partners.
    conflicting: BTreeSet<String>,
}

/// What one match keeps once the statement's are reconciled.
#[derive(Default)]
pub(super) struct Settled {
    /// The pins that it pairs, in their order.
    pub(super) paired: Vec<(String, String)>,
    /// The pins that it lists without an image, in their order.
    pub(super) lone: Vec<Lone>,
}

/// The pins that two sets of rows of cells pair, and those of either that the
/// match lists without an image.
struct CellMatch {
    paired: Vec<(String, String)>,
    unpaired: Vec<Lone>,
    /// Of each of the two sets, its net, and where a pin of it is listed that
    /// this match pairs and another point of the statement doesn't.
    sets: [(String, Span); 2],
}

/// One of two sets whose pins are matched.
struct Side<'m> {
    net: &'m str,
    /// The pins that may pair.
    pins: Vec<CellPinCandidate<'m>>,
    /// The pins that are listed where they don't pair, whether or not the
    /// match says why.
    taken: Vec<&'m str>,
    /// Where a pin of it is listed.
    at: Box<dyn Fn(&str) -> Span + 'm>,
    /// As [`CellMatch::sets`].
    range: Span,
}

/// A set of a row of cells: its band, its half and its net.
type CellSetKey = (Id, Option<Half>, String);

/// Which joins take pins of two sets that a statement pairs.
#[derive(Default)]
struct CellSetPairUsage {
    has_filtered_routed: bool,
    has_unfiltered_routed: bool,
}

/// One of two sets of rows of cells that a statement pairs at a point, with
/// what the joins there make of it.
#[derive(Clone, Copy)]
struct CellSet<'m> {
    set: &'m Set,
    band: Id,
    made: Option<&'m Made>,
}

/// What a statement's rows of cells' pins are matched by.
struct Matcher<'m, 'a> {
    expander: &'m Expander<'a>,
    s: &'m Symmetry,
    /// As [`Expander::pairs`] takes it.
    centre: Option<i64>,
    site_table: &'m SymmetrySiteTable<'a>,
    /// Which joins take pins of each two sets that the statement pairs.
    usage: BTreeMap<(CellSetKey, CellSetKey), CellSetPairUsage>,
    /// The contacts that the statement's joins take of each set.
    routed: BTreeMap<CellSetKey, BTreeSet<String>>,
}

fn canonical_set_pair(a: &CellSetKey, b: &CellSetKey) -> (CellSetKey, CellSetKey) {
    if a <= b {
        (a.clone(), b.clone())
    } else {
        (b.clone(), a.clone())
    }
}

impl Lone {
    pub(super) fn new(contact: &str, net: &str, range: Span, reason: &'static str) -> Self {
        Self {
            contact: contact.to_string(),
            net: net.to_string(),
            range,
            reason,
        }
    }
}

impl<'m> Side<'m> {
    /// The pins `found` that the match gives a reason for, now `seen`.
    fn given(
        &self,
        found: Vec<(&'m str, &'static str)>,
        seen: &mut BTreeSet<&'m str>,
    ) -> Vec<Lone> {
        found
            .into_iter()
            .map(|(pin, reason)| {
                seen.insert(pin);
                Lone::new(pin, self.net, (self.at)(pin), reason)
            })
            .collect()
    }

    /// The pins `taken` that the match says nothing of, not yet `seen`.
    fn left_over(&self, seen: &mut BTreeSet<&'m str>) -> Vec<Lone> {
        self.taken
            .iter()
            .filter(|pin| !pin.is_empty() && seen.insert(pin))
            .map(|pin| Lone::new(pin, self.net, (self.at)(pin), ""))
            .collect()
    }
}

impl CellMatch {
    /// The match of the pins of `a` and `b` under `mirror`, their vertical
    /// centre `centre_y` where it is known.
    fn of<'m>(a: &Side<'m>, b: &Side<'m>, mirror: Mirror, centre_y: Option<i64>) -> Self {
        let found = match_cell_pins(&a.pins, &b.pins, mirror, centre_y, mirror.kind);
        let mut seen_a: BTreeSet<&str> = found.paired.iter().map(|(p, _)| *p).collect();
        let mut seen_b: BTreeSet<&str> = found.paired.iter().map(|(_, q)| *q).collect();
        let mut unpaired = a.given(found.unpaired_a, &mut seen_a);
        unpaired.extend(b.given(found.unpaired_b, &mut seen_b));
        unpaired.extend(a.left_over(&mut seen_a));
        unpaired.extend(b.left_over(&mut seen_b));
        Self {
            paired: found
                .paired
                .into_iter()
                .map(|(p, q)| (p.to_string(), q.to_string()))
                .collect(),
            unpaired,
            sets: [(a.net.to_string(), a.range), (b.net.to_string(), b.range)],
        }
    }
}

impl CellMatches {
    /// The matches of statement `s` over `expander`'s points, its centre
    /// `centre` as [`Expander::pairs`] takes it.
    pub(super) fn of<'a>(
        expander: &Expander<'a>,
        s: &Symmetry,
        centre: Option<i64>,
        site_table: &SymmetrySiteTable<'a>,
    ) -> Self {
        let matcher = Matcher::new(expander, s, centre, site_table);
        let mut entries = Vec::with_capacity(s.judged.images.len());
        let mut extra = Vec::new();
        for (a, b) in &s.judged.images {
            let Some((ours, theirs)) = matcher.cell_sets(a, b) else {
                entries.push(None);
                continue;
            };
            let is_row_line =
                a.line == Line::Line(ours.set.of.band) && b.line == Line::Line(theirs.set.of.band);
            let narrowed = ours.filtered() || theirs.filtered();
            if is_row_line && narrowed && ours.made.is_some() && theirs.made.is_some() {
                extra.extend(matcher.unrouted_exports(ours, theirs));
            }
            entries.push(matcher.entry(ours, theirs, is_row_line));
        }
        Self::reconciled(entries, extra)
    }

    /// `entries` and `extra` with the pins that they contradict each other
    /// over.
    fn reconciled(entries: Vec<Option<CellMatch>>, extra: Vec<CellMatch>) -> Self {
        // Statement-wide reconciliation: any pin assigned multiple distinct
        // partners across points of the statement, or left unpaired by any
        // point of it, cannot hold a valid partner anywhere in it.
        let mut partners: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let mut invalid: BTreeSet<String> = BTreeSet::new();
        for entry in entries.iter().flatten().chain(&extra) {
            for (p, q) in &entry.paired {
                partners.entry(p).or_default().insert(q);
                partners.entry(q).or_default().insert(p);
            }
            invalid.extend(entry.unpaired.iter().map(|lone| lone.contact.clone()));
        }
        let conflicting: BTreeSet<String> = partners
            .iter()
            .filter(|(_, set)| set.len() > 1)
            .map(|(k, _)| k.to_string())
            .collect();
        invalid.extend(conflicting.iter().cloned());
        Self {
            entries,
            extra,
            invalid,
            conflicting,
        }
    }

    /// What the match of the statement's `index`th two images keeps, if they
    /// have one.
    pub(super) fn entry(&self, index: usize) -> Option<Settled> {
        self.entries[index].as_ref().map(|m| self.settled(m))
    }

    /// What the matches of the exports beside the entries' keep.
    pub(super) fn extra(&self) -> impl Iterator<Item = Settled> {
        self.extra.iter().map(|m| self.settled(m))
    }

    /// What `found` keeps: its pairs whose pins hold no other partner in the
    /// statement; the pins of the others join those that it lists, each once.
    fn settled(&self, found: &CellMatch) -> Settled {
        const CONFLICT_REASON: &str =
            "different joins pair this pin with conflicting mirror partners";
        let mut settled = Settled {
            paired: Vec::new(),
            lone: found.unpaired.clone(),
        };
        let mut listed: BTreeSet<&str> =
            found.unpaired.iter().map(|l| l.contact.as_str()).collect();
        for (p, q) in &found.paired {
            if !self.invalid.contains(p) && !self.invalid.contains(q) {
                settled.paired.push((p.clone(), q.clone()));
                continue;
            }
            let reason = if self.conflicting.contains(p) || self.conflicting.contains(q) {
                CONFLICT_REASON
            } else {
                ""
            };
            for (pin, (net, range)) in [p, q].into_iter().zip(&found.sets) {
                if listed.insert(pin) {
                    settled.lone.push(Lone::new(pin, net, *range, reason));
                }
            }
        }
        settled
    }
}

impl<'m> CellSet<'m> {
    fn key(&self) -> CellSetKey {
        (self.band, self.set.of.half, self.set.net.clone())
    }

    /// Whether a join there narrows its pins.
    fn filtered(&self) -> bool {
        self.made.is_some_and(|m| m.filtered)
    }

    /// Its contacts that the joins there take.
    fn taken(&self) -> Vec<&'m str> {
        let nodes = self.made.into_iter().flat_map(|m| &m.nodes);
        nodes.map(|n| n.contact.as_str()).collect()
    }
}

impl<'m, 'a: 'm> Matcher<'m, 'a> {
    /// A matcher of the rows of cells' pins of `s`, with what the statement's
    /// joins take of each of its sets.
    fn new(
        expander: &'m Expander<'a>,
        s: &'m Symmetry,
        centre: Option<i64>,
        site_table: &'m SymmetrySiteTable<'a>,
    ) -> Self {
        let mut matcher = Self {
            expander,
            s,
            centre,
            site_table,
            usage: BTreeMap::new(),
            routed: BTreeMap::new(),
        };
        for (a, b) in &s.judged.images {
            let Some((ours, theirs)) = matcher.cell_sets(a, b) else {
                continue;
            };
            let (key_a, key_b) = (ours.key(), theirs.key());
            let usage = matcher
                .usage
                .entry(canonical_set_pair(&key_a, &key_b))
                .or_default();
            for (made, key) in [(ours.made, key_a), (theirs.made, key_b)] {
                if let Some(made) = made {
                    if made.filtered {
                        usage.has_filtered_routed = true;
                    } else {
                        usage.has_unfiltered_routed = true;
                    }
                    let routed = matcher.routed.entry(key).or_default();
                    for node in &made.nodes {
                        if !node.contact.is_empty() {
                            routed.insert(node.contact.clone());
                        }
                    }
                }
            }
        }
        matcher
    }

    /// The sets of points `a` and `b`, where both are sets of rows of cells.
    fn cell_sets(&self, a: &'m Point, b: &'m Point) -> Option<(CellSet<'m>, CellSet<'m>)> {
        let of = |point: &'m Point| -> Option<CellSet<'m>> {
            let Place::Set(set) = &point.place else {
                return None;
            };
            let band = self.expander.lines.band(set.of.band);
            matches!(self.expander.variant.thing(band).def, Def::Cells(_)).then(|| CellSet {
                set,
                band,
                made: self.expander.points.get(point),
            })
        };
        Some((of(a)?, of(b)?))
    }

    /// The match of `ours` and `theirs`, two sets that the statement pairs at
    /// two points: on the rows' own lines, where `is_row_line`, of every pin of
    /// the rows unless a join there narrows them, or of their unrouted exports
    /// alone where the statement's only joins on them are filtered ones on
    /// tracks; else of the pins that the joins take. `None` where there is
    /// nothing to compare.
    fn entry(
        &self,
        ours: CellSet<'m>,
        theirs: CellSet<'m>,
        is_row_line: bool,
    ) -> Option<CellMatch> {
        let sides = match (ours.made, theirs.made) {
            (None, None) if is_row_line => {
                let usage = &self.usage[&canonical_set_pair(&ours.key(), &theirs.key())];
                if usage.has_filtered_routed && !usage.has_unfiltered_routed {
                    return self.unrouted_exports(ours, theirs);
                }
                [ours, theirs].map(|c| self.exported_side(c, &self.row_contacts(c), Vec::new()))
            }
            (x, y) if is_row_line && !ours.filtered() && !theirs.filtered() => {
                let both = x.is_some() && y.is_some();
                [ours, theirs].map(|c| self.whole_row_side(c, both))
            }
            (Some(x), Some(y)) => [taken_side(ours, x), taken_side(theirs, y)],
            _ => {
                // A filtered join whose image takes nothing: its pins have none.
                let (cells, made) = [ours, theirs]
                    .into_iter()
                    .find_map(|c| Some((c, c.made.filter(|m| m.filtered)?)))?;
                return Some(CellMatch {
                    paired: Vec::new(),
                    unpaired: (cells.taken().into_iter())
                        .map(|pin| Lone::new(pin, &cells.set.net, made.range, ""))
                        .collect(),
                    sets: [ours, theirs].map(|c| {
                        let range = c.made.map_or(self.s.range, |m| m.range);
                        (c.set.net.clone(), range)
                    }),
                });
            }
        };
        Some(self.matched([ours, theirs], &sides))
    }

    /// The match of the pins of `ours` and `theirs` that `interface(...)`
    /// exports and no join of the statement takes; `None` where neither has
    /// any.
    fn unrouted_exports(&self, ours: CellSet<'m>, theirs: CellSet<'m>) -> Option<CellMatch> {
        let [exp_a, exp_b] = [ours, theirs].map(|c| {
            let routed = self.routed.get(&c.key());
            let mut contacts = self.site_table.exported_contacts(
                self.expander.variant,
                c.band,
                &c.set.net,
                c.set.of.half,
            );
            contacts.retain(|c| !routed.is_some_and(|r| r.contains(&c.name)));
            contacts
        });
        if exp_a.is_empty() && exp_b.is_empty() {
            return None;
        }
        let sides = [(ours, exp_a), (theirs, exp_b)].map(|(c, contacts)| {
            let taken = contacts.iter().map(|c| c.name.as_str()).collect();
            self.exported_side(c, &contacts, taken)
        });
        Some(self.matched([ours, theirs], &sides))
    }

    /// The match of `sides`, the pins of the two `sets`, under the statement.
    fn matched(&self, [ours, theirs]: [CellSet<'m>; 2], [a, b]: &[Side<'m>; 2]) -> CellMatch {
        let mirror = self.expander.set_mirror(self.s, self.centre, ours.set);
        let centre_y = (self.expander).written_centre_y(self.s, ours.band, theirs.band);
        CellMatch::of(a, b, mirror, centre_y)
    }

    /// Every pin of `cells`' row that may pair: its contacts and the optional
    /// sites that `interface(...)` exports.
    fn row_contacts(&self, cells: CellSet<'m>) -> Vec<&'m Contact> {
        self.expander
            .contacts_for_cell_pin_match(cells.set, self.site_table)
    }

    /// The side of `contacts` of `cells`, each listed where `interface(...)`
    /// exports it, `taken` even where the match gives no reason.
    fn exported_side(
        &self,
        cells: CellSet<'m>,
        contacts: &[&'m Contact],
        taken: Vec<&'m str>,
    ) -> Side<'m> {
        let exported = self.export_spans(cells);
        Side {
            net: &cells.set.net,
            pins: self.site_table.candidates_for(contacts),
            taken,
            range: exported(None),
            at: Box::new(move |pin| exported(Some(pin))),
        }
    }

    /// The side of the whole row of `cells`, each pin listed at the join of
    /// the row's own line, if there is one, else where it is exported; where
    /// `both` sets' rows have one, each pin that it takes is listed.
    fn whole_row_side(&self, cells: CellSet<'m>, both: bool) -> Side<'m> {
        let exported = self.export_spans(cells);
        let joined = cells.made.map(|m| m.range);
        Side {
            net: &cells.set.net,
            pins: self.site_table.candidates_for(&self.row_contacts(cells)),
            taken: if both { cells.taken() } else { Vec::new() },
            at: Box::new(move |pin| joined.unwrap_or_else(|| exported(Some(pin)))),
            range: joined.unwrap_or(self.s.range),
        }
    }

    /// Where `interface(...)` exports a pin of `cells`, or of no pin the set,
    /// else the statement.
    fn export_spans(&self, cells: CellSet<'m>) -> impl Fn(Option<&str>) -> Span + use<'m, 'a> {
        let (table, fallback) = (self.site_table, self.s.range);
        move |pin| {
            table
                .export_span(cells.band, &cells.set.net, pin)
                .unwrap_or(fallback)
        }
    }
}

/// The side of the pins of `cells` that `made`, a join, takes, each listed at
/// it.
fn taken_side<'m>(cells: CellSet<'m>, made: &'m Made) -> Side<'m> {
    let range = made.range;
    Side {
        net: &cells.set.net,
        pins: (made.nodes.iter())
            .map(|n| CellPinCandidate {
                name: n.contact.as_str(),
                window: n.window.clone(),
                site_region: n.site_region.as_ref(),
                layer: n.layer.as_str(),
            })
            .collect(),
        taken: cells.taken(),
        at: Box::new(move |_| range),
        range,
    }
}
