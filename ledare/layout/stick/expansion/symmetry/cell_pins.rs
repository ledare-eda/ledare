// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows of cells' pins under a symmetry statement: which pins of two sets
//! are each other's images, one to one ([`match_cell_pins`]), and the list of
//! those that a statement gives no image (`Expanded.unpaired`).

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Rect;
use expansion_rust_proto::ledare::stick::UnpairedPin;
use placed_rust_proto::ledare::rows::Contact;
use stick_frontend::Span;
use stick_frontend::variant::{Set, SymmetryKind};

use super::Expander;
use super::images::{Mirror, images, mirrored};
use super::sites::SymmetrySiteTable;
use crate::contacts::window;

/// A placed cell pin candidate from one side of a paired set, for cell-pin
/// matching (`match_cell_pins`).
pub(super) struct CellPinCandidate<'a> {
    pub(super) name: &'a str,
    pub(super) window: Rect,
    pub(super) site_region: Option<&'a physical_interface::Region>,
    pub(super) layer: &'a str,
}

/// Outcome of matching cell pins of two paired sets (`match_cell_pins`):
/// one-to-one matched pairs plus any leftover candidates from stacked buckets
/// (`ps.len() > 1 || qs.len() > 1`) to list in `Expanded.unpaired`.
pub(super) struct CellPinMatch<'a> {
    pub(super) paired: Vec<(&'a str, &'a str)>,
    pub(super) unpaired_a: Vec<(&'a str, &'static str)>,
    pub(super) unpaired_b: Vec<(&'a str, &'static str)>,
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
pub(super) fn match_cell_pins<'a>(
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
                ps[0].site_region,
                ps[0].layer,
                &qs[0].window,
                qs[0].site_region,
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
                            p.site_region,
                            p.layer,
                            &q.window,
                            q.site_region,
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
                        p.site_region,
                        p.layer,
                        &q.window,
                        q.site_region,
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
                            p.site_region,
                            p.layer,
                            &q.window,
                            q.site_region,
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

impl<'a> Expander<'a> {
    /// Contacts participating in cell-pin symmetry matching for `set`: all
    /// default contacts of `set` plus any optional sites explicitly exported by
    /// `self.variant.interface` on `set`'s band, half, and net.
    pub(super) fn contacts_for_cell_pin_match<'b>(
        &'b self,
        set: &Set,
        site_table: &SymmetrySiteTable<'a>,
    ) -> Vec<&'b Contact>
    where
        'a: 'b,
    {
        let mut out = self.contacts_of(set);
        let band = self.lines.band(set.of.band);
        let mut seen: BTreeSet<&str> = out.iter().map(|c| c.name.as_str()).collect();
        for c in site_table.exported_contacts(self.variant, band, &set.net, set.of.half) {
            if c.optional_site && seen.insert(c.name.as_str()) {
                out.push(c);
            }
        }
        out
    }

    /// Lists `contact`, a row of cells' pin of `net` that `statement`, the
    /// statement's correspondence's name and its place, gives no image,
    /// taken at `range`, once for each statement (`Expanded.unpaired`).
    pub(super) fn list_unpaired(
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

    /// Lists each child site exported by `interface(...)` that a symmetry
    /// statement compares, its row among the statement's lines, and gives no
    /// other pin as image: no pin of the partner net at its mirror place on its
    /// layer, in the row that the statement takes its row to, as the rows place
    /// them, but the pin itself where it stands on the axis.
    pub(in crate::expand) fn unpaired_exported(&mut self, site_table: &SymmetrySiteTable<'a>) {
        let variant = self.variant;
        let several = variant.frames.len() > 1;
        // Optional sites participate in symmetry pairing only when actively
        // exported or joined by the layout.
        let mut active_optional: BTreeSet<String> = site_table
            .exported
            .iter()
            .filter(|e| e.contact.optional_site)
            .map(|e| e.contact.name.clone())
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
                for exp in &site_table.exported {
                    let contact = exp.contact;
                    let band = exp.band;
                    let Some(&(a, b)) = s
                        .judged
                        .lines
                        .iter()
                        .find(|(a, b)| *a == band || *b == band)
                    else {
                        continue;
                    };
                    let image = if a == band { b } else { a };
                    let own_label = variant.thing(band).label.as_deref().unwrap_or_default();
                    let Some(own) = self.placed.row(own_label) else {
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
                    let partner = s.partner(exp.net);
                    let imaged = site_table.band_sites(image).any(|cand| {
                        cand.contact.name != contact.name
                            && (!cand.contact.optional_site
                                || active_optional.contains(cand.contact.name.as_str()))
                            && cand.net == partner
                            && site_table.contacts_mirror(contact, cand.contact, mirror)
                    });
                    if !imaged {
                        self.list_unpaired(&contact.name, exp.net, (&name, s.range), exp.range, "");
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "cell_pins_tests.rs"]
mod tests;
