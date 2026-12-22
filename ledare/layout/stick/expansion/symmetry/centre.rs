// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A symmetry statement's centre, its correspondence's `about`: the contacts
//! that a written `about` names, or else two of the statement's candidate sets
//! that are each other's images.

use std::collections::BTreeSet;

use graph_rust_proto::ledare::routing::node;
use placed_rust_proto::ledare::rows::Contact;
use stick_frontend::variant::{Def, Half, Id, Part, Set, Symmetry, SymmetryKind};

use super::Expander;
use super::cell_pins::match_cell_pins;
use super::images::Mirror;
use super::sites::SymmetrySiteTable;
use crate::contacts::{self, window};

/// Failure when resolving an explicit `half_turn(about = ...)` contact set.
enum AboutContactsError {
    /// An `inner`/`outer` part asked for more contacts than placed.
    Part(Part, usize),
    /// A pin or site filter (`only`/`without`/`only_sites`/`without_sites`)
    /// named an unknown or invalid target.
    Filter(String),
}

impl<'a> Expander<'a> {
    /// `s`'s centre: two contacts that are each other's images. A written
    /// `about` binds: where its sets' first contacts can't give it, it is
    /// refused at its place, and no other is searched.
    pub(super) fn about(
        &mut self,
        s: &Symmetry,
        statement: &str,
        site_table: &SymmetrySiteTable<'a>,
    ) -> Option<(String, String)> {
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
                    let a_live: Vec<&Contact> = a
                        .iter()
                        .copied()
                        .filter(|c| a_names.contains(c.name.as_str()))
                        .collect();
                    let b_live: Vec<&Contact> = b
                        .iter()
                        .copied()
                        .filter(|d| b_names.contains(d.name.as_str()))
                        .collect();
                    let a_cands = site_table.candidates_for(&a_live);
                    let b_cands = site_table.candidates_for(&b_live);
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
                    b.iter().find_map(|d| {
                        let b_node = self.pin_nodes.get(&d.name)?;
                        site_table
                            .contacts_mirror(c, d, mirror)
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

    /// For a `mirror_y` whose axis height is free (`s.judged.free`) in a
    /// frame whose rows have no `|` to give a mirrored contact pair, any
    /// taken native pin of `frame` paired with itself: `graph_rows.rs` checks
    /// that `Correspondence.about` names two native pins even though
    /// `Transform::MIRROR_Y` with `free = [Y]` reads `about` for neither axis.
    pub(super) fn free_mirror_y_about(&self, frame: Id) -> Option<(String, String)> {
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
    pub(super) fn about_parts(&mut self, s: &Symmetry) -> bool {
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
    pub(super) fn written_about(&self, s: &Symmetry) -> Option<(&Contact, &Contact)> {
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
        let (kinds, _) = super::super::kinds(&self.variant.thing(band).def, &set.net, set.gate);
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

    /// Candidate contacts of `set` for automatic symmetry centre discovery:
    /// default contacts first, followed by any optional site contacts on the
    /// same row, half, kind, and net that are already graph pins.
    fn centre_contacts_of(&self, set: &Set) -> Vec<&Contact> {
        let mut out = self.contacts_of(set);
        let band = self.lines.band(set.of.band);
        let (kinds, _) = super::super::kinds(&self.variant.thing(band).def, &set.net, set.gate);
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
}

#[cfg(test)]
#[path = "centre_tests.rs"]
mod tests;
