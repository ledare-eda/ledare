// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The placed contacts by name, by band and by net, with the child sites that
//! `interface(...)` exports, as the symmetry statements look them up
//! ([`SymmetrySiteTable`]).

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Rect;
use placed_rust_proto::ledare::rows::{Contact, Rows};
use stick_frontend::Span;
use stick_frontend::variant::{AccessExpr, Def, Half, Id, PortBody, Variant};

use super::Expander;
use super::cell_pins::CellPinCandidate;
use super::images::{Mirror, checked_contact_region, images};
use crate::contacts::{self, window};

/// Pre-indexed placed contact with its decoded exact canonical site region for
/// symmetry pairing and unpaired-site reporting.
pub(super) struct SymmetrySite<'a> {
    pub(super) contact: &'a Contact,
    window: Rect,
    site_region: Option<physical_interface::Region>,
    layer: &'a str,
    pub(super) net: &'a str,
}

impl<'a> SymmetrySite<'a> {
    fn candidate(&self) -> CellPinCandidate<'_> {
        CellPinCandidate {
            name: self.contact.name.as_str(),
            window: self.window.clone(),
            site_region: self.site_region.as_ref(),
            layer: self.layer,
        }
    }
}

/// An actively exported child site from `Variant.interface`, resolved once in
/// [`SymmetrySiteTable`].
pub(super) struct ExportedSite<'a> {
    pub(super) contact: &'a Contact,
    pub(super) band: Id,
    pub(super) net: &'a str,
    pub(super) range: Span,
}

/// Unified table of placed sites (with pre-decoded exact canonical regions) and
/// authored `interface(...)` child-site exports for Stick symmetry expansion.
pub(in crate::expand) struct SymmetrySiteTable<'a> {
    by_name: BTreeMap<&'a str, SymmetrySite<'a>>,
    by_band: BTreeMap<Id, Vec<&'a str>>,
    pub(super) exported: Vec<ExportedSite<'a>>,
    exported_by_band_net: BTreeMap<(Id, &'a str), Vec<usize>>,
    export_span_by_contact: BTreeMap<(Id, &'a str, &'a str), Span>,
    export_span_by_band_net: BTreeMap<(Id, &'a str), Span>,
}

impl<'a> SymmetrySiteTable<'a> {
    /// Builds the table once from `expander` and `rows`, decoding every placed
    /// canonical site region and resolving every `interface(...)` child-site
    /// export into one unified lookup structure.
    fn build(expander: &mut Expander<'a>, rows: &'a Rows) -> Self {
        let variant = expander.variant;
        let mut band_by_row: BTreeMap<&str, Id> = BTreeMap::new();
        let mut span_by_row: BTreeMap<&str, Span> = BTreeMap::new();
        for (i, thing) in variant.things.iter().enumerate() {
            if let Some(label) = thing.label.as_deref()
                && matches!(
                    thing.def,
                    Def::Row(_)
                        | Def::Resistors(_)
                        | Def::Capacitors(_)
                        | Def::CapacitorUnits(_)
                        | Def::Diodes(_)
                        | Def::Cells(_)
                        | Def::Rail(_)
                )
            {
                band_by_row.insert(label, Id(i as u32));
                span_by_row.insert(label, thing.range);
            }
        }
        let mut by_name: BTreeMap<&'a str, SymmetrySite<'a>> = BTreeMap::new();
        let mut by_band: BTreeMap<Id, Vec<&'a str>> = BTreeMap::new();
        for row in &rows.rows {
            let Some(&band) = band_by_row.get(row.name.as_str()) else {
                continue;
            };
            let row_span = span_by_row
                .get(row.name.as_str())
                .copied()
                .unwrap_or_default();
            let list = by_band.entry(band).or_default();
            for contact in &row.contacts {
                let name = contact.name.as_str();
                list.push(name);
                let site_region = match checked_contact_region(contact) {
                    Ok(region) => region,
                    Err(msg) => {
                        expander.fail(row_span, msg);
                        None
                    }
                };
                by_name.entry(name).or_insert_with(|| SymmetrySite {
                    contact,
                    window: window(contact),
                    site_region,
                    layer: contacts::layer_of(contact),
                    net: contacts::net_of(contact),
                });
            }
        }
        let mut table = Self {
            by_name,
            by_band,
            exported: Vec::new(),
            exported_by_band_net: BTreeMap::new(),
            export_span_by_contact: BTreeMap::new(),
            export_span_by_band_net: BTreeMap::new(),
        };
        let Some(iface) = variant.interface.as_ref() else {
            return table;
        };
        let cell_bands: Vec<(Id, &str)> = variant
            .things
            .iter()
            .enumerate()
            .filter_map(|(i, thing)| match &thing.def {
                Def::Cells(_) => Some((Id(i as u32), thing.label.as_deref()?)),
                _ => None,
            })
            .collect();
        let find_device_band =
            |device: &str| -> Option<(Id, &'a placed_rust_proto::ledare::rows::Row)> {
                for &(band, label) in &cell_bands {
                    let Def::Cells(cells) = &variant.thing(band).def else {
                        continue;
                    };
                    let direct = cells.pattern.left.iter().any(|d| d == device)
                        || cells
                            .pattern
                            .right
                            .as_ref()
                            .is_some_and(|r| r.iter().any(|d| d == device));
                    if direct {
                        return expander.placed.row(label).map(|row| (band, row));
                    }
                }
                None
            };
        let mut seen: BTreeSet<(&'a str, Id)> = BTreeSet::new();
        let mut record =
            |table: &mut Self, contact: &'a Contact, band: Id, net: &'a str, range: Span| {
                table
                    .export_span_by_band_net
                    .entry((band, net))
                    .or_insert(range);
                table
                    .export_span_by_contact
                    .entry((band, net, contact.name.as_str()))
                    .or_insert(range);
                if seen.insert((contact.name.as_str(), band)) {
                    let idx = table.exported.len();
                    table.exported.push(ExportedSite {
                        contact,
                        band,
                        net,
                        range,
                    });
                    table
                        .exported_by_band_net
                        .entry((band, net))
                        .or_default()
                        .push(idx);
                }
            };
        fn walk_expr<'a>(
            expander: &Expander<'a>,
            table: &mut SymmetrySiteTable<'a>,
            net: &'a str,
            expr: &AccessExpr,
            find_device_band: &impl Fn(&str) -> Option<(Id, &'a placed_rust_proto::ledare::rows::Row)>,
            record: &mut impl FnMut(&mut SymmetrySiteTable<'a>, &'a Contact, Id, &'a str, Span),
        ) {
            match expr {
                AccessExpr::Site { pin, range } => {
                    if let Some((band, row)) = find_device_band(&pin.device) {
                        table
                            .export_span_by_band_net
                            .entry((band, net))
                            .or_insert(*range);
                        if let Ok(c) = expander.placed.select_child_site(
                            row,
                            &pin.device,
                            &pin.terminal,
                            pin.site.as_ref().map(|s| s.value.as_str()),
                            "symmetry",
                        ) {
                            record(table, c, band, net, *range);
                        }
                    }
                }
                AccessExpr::ContactSet(cs) => {
                    let band = expander.lines.band(cs.of.band);
                    if cs.net == net {
                        table
                            .export_span_by_band_net
                            .entry((band, net))
                            .or_insert(cs.range);
                        for c in expander.resolve_contact_set_readonly(cs) {
                            record(table, c, band, net, cs.range);
                        }
                    }
                }
                AccessExpr::Union { items, .. } => {
                    for item in items {
                        walk_expr(expander, table, net, item, find_device_band, record);
                    }
                }
                _ => {}
            }
        }
        for port in &iface.ports {
            let net = port.name.as_str();
            match &port.body {
                PortBody::Single(expr) => {
                    walk_expr(
                        expander,
                        &mut table,
                        net,
                        expr,
                        &find_device_band,
                        &mut record,
                    );
                }
                PortBody::Sites { sites, .. } => {
                    for site in sites {
                        walk_expr(
                            expander,
                            &mut table,
                            net,
                            &site.access,
                            &find_device_band,
                            &mut record,
                        );
                    }
                }
                PortBody::Forward {
                    instance,
                    child_port,
                    ..
                } => {
                    for &(band, label) in &cell_bands {
                        let Def::Cells(cells) = &variant.thing(band).def else {
                            continue;
                        };
                        let target = if cells.pattern.left.iter().any(|d| d == instance)
                            || cells
                                .pattern
                                .right
                                .as_ref()
                                .is_some_and(|r| r.iter().any(|d| d == instance))
                        {
                            Some((instance.as_str(), child_port.as_str()))
                        } else if let Some(sub) = &cells.subcell
                            && variant.callees.iter().any(|p| {
                                p.name == *sub && p.instances.iter().any(|x| x == instance)
                            })
                        {
                            Some((sub.as_str(), net))
                        } else {
                            None
                        };
                        let Some((dev, term)) = target else {
                            continue;
                        };
                        table
                            .export_span_by_band_net
                            .entry((band, net))
                            .or_insert(port.range);
                        if let Some(row) = expander.placed.row(label) {
                            for c in &row.contacts {
                                if c.device == dev && c.terminal == term {
                                    record(&mut table, c, band, net, port.range);
                                }
                            }
                        }
                    }
                }
            }
        }
        table
    }

    pub(super) fn band_sites(&self, band: Id) -> impl Iterator<Item = &SymmetrySite<'a>> {
        self.by_band
            .get(&band)
            .into_iter()
            .flatten()
            .filter_map(|name| self.by_name.get(name))
    }

    pub(super) fn candidates_for(&self, contacts: &[&'a Contact]) -> Vec<CellPinCandidate<'_>> {
        contacts
            .iter()
            .map(|c| match self.by_name.get(c.name.as_str()) {
                Some(site) => site.candidate(),
                None => CellPinCandidate {
                    name: c.name.as_str(),
                    window: window(c),
                    site_region: None,
                    layer: contacts::layer_of(c),
                },
            })
            .collect()
    }

    pub(super) fn contacts_mirror(&self, a: &'a Contact, b: &'a Contact, mirror: Mirror) -> bool {
        match (
            self.by_name.get(a.name.as_str()),
            self.by_name.get(b.name.as_str()),
        ) {
            (Some(sa), Some(sb)) => images(
                &sa.window,
                sa.site_region.as_ref(),
                sa.layer,
                &sb.window,
                sb.site_region.as_ref(),
                sb.layer,
                mirror,
            ),
            _ => {
                let Ok(a_reg) = checked_contact_region(a) else {
                    return false;
                };
                let Ok(b_reg) = checked_contact_region(b) else {
                    return false;
                };
                images(
                    &window(a),
                    a_reg.as_ref(),
                    contacts::layer_of(a),
                    &window(b),
                    b_reg.as_ref(),
                    contacts::layer_of(b),
                    mirror,
                )
            }
        }
    }

    pub(super) fn contacts_have_bijective_images(
        &self,
        p: &[&'a Contact],
        q: &[&'a Contact],
        mirror: Mirror,
    ) -> bool {
        if p.len() != q.len() {
            return false;
        }
        let n = p.len();
        if n == 0 {
            return true;
        }
        let adj: Vec<Vec<usize>> = (0..n)
            .map(|i| {
                (0..n)
                    .filter(|&j| self.contacts_mirror(p[i], q[j], mirror))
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

    pub(super) fn exported_contacts(
        &self,
        variant: &Variant,
        band: Id,
        net: &str,
        half: Option<Half>,
    ) -> Vec<&'a Contact> {
        let Some(indices) = self.exported_by_band_net.get(&(band, net)) else {
            return Vec::new();
        };
        let in_half = |device: &str| -> bool {
            let Some(h) = half else {
                return true;
            };
            let Def::Cells(cells) = &variant.thing(band).def else {
                return true;
            };
            device.is_empty()
                || cells.pattern.left.is_empty()
                || cells
                    .pattern
                    .half(Some(h))
                    .iter()
                    .any(|d| d.as_str() == device)
        };
        indices
            .iter()
            .map(|&i| self.exported[i].contact)
            .filter(|c| in_half(&c.device))
            .collect()
    }

    pub(super) fn export_span(
        &self,
        band: Id,
        net: &str,
        contact: Option<&Contact>,
    ) -> Option<Span> {
        if let Some(c) = contact
            && let Some(&range) = self
                .export_span_by_contact
                .get(&(band, net, c.name.as_str()))
        {
            return Some(range);
        }
        self.export_span_by_band_net.get(&(band, net)).copied()
    }
}

impl<'a> Expander<'a> {
    /// Builds the unified [`SymmetrySiteTable`] once for symmetry expansion.
    pub(in crate::expand) fn symmetry_site_table(
        &mut self,
        rows: &'a Rows,
    ) -> SymmetrySiteTable<'a> {
        SymmetrySiteTable::build(self, rows)
    }
}
