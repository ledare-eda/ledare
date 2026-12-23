// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of a set of contacts or gate straps ([`Checker::set`]): whose
//! it is, the pins that `only` and `without` keep of it, and that the joins
//! of one wire or strap take its pins and its parts once.

use std::collections::{BTreeMap, BTreeSet};

use crate::document::Span;
use crate::variant::*;

use super::Checker;

impl<'a> Checker<'a> {
    /// Whether `band` supports `only`/`without` pin filters: a row of schematic
    /// instances (`cells(...)` with a pattern, not a subcell) or a passive row.
    pub(super) fn filterable_row(&self, band: Id) -> bool {
        match &self.v.thing(band).def {
            Def::Cells(c) => c.subcell.is_none(),
            Def::Resistors(_) | Def::Capacitors(_) | Def::CapacitorUnits(_) | Def::Diodes(_) => {
                true
            }
            _ => false,
        }
    }

    /// All schematic `(device, terminal)` contact pins of `of` on `net`, for
    /// a filterable row (empty otherwise).
    fn row_pins(&self, of: Of, net: &str) -> BTreeSet<(String, String)> {
        let mut found = BTreeSet::new();
        let (pattern, cells, diode, terminals): (&Pattern, bool, bool, &[&str]) =
            match &self.v.thing(of.band).def {
                Def::Cells(c) if c.subcell.is_none() => (&c.pattern, true, false, &[]),
                Def::Resistors(r) => (&r.pattern, false, false, &["a", "b"]),
                Def::Capacitors(c) => (&c.pattern, false, false, &["a", "b"]),
                Def::CapacitorUnits(u) => (&u.pattern, false, false, &["a", "b"]),
                Def::Diodes(d) => (&d.pattern, false, true, &["a", "c"]),
                _ => return found,
            };
        for device in pattern.half(of.half) {
            let Some(d) = self.facts.devices.get(device.as_str()) else {
                continue;
            };
            if cells {
                for (term, term_net) in &d.terminals {
                    if term_net == net {
                        found.insert((device.clone(), term.clone()));
                    }
                }
            } else {
                let body = if diode { self.facts.body(device) } else { None };
                for &t in terminals {
                    if Some(t) != body && d.net(t) == Some(net) {
                        found.insert((device.clone(), t.to_string()));
                    }
                }
            }
        }
        found
    }

    /// The schematic `(device, terminal)` pins of `of` on `net` kept by `pins`
    /// (or all of them when `pins` is `None`), for a filterable row.
    pub(super) fn selected_pins(
        &self,
        of: Of,
        net: &str,
        pins: Option<&PinFilter>,
    ) -> BTreeSet<(String, String)> {
        let all = self.row_pins(of, net);
        match pins {
            None => all,
            Some(filter) => all
                .into_iter()
                .filter(|(device, terminal)| filter.matches(device, terminal))
                .collect(),
        }
    }

    /// The earliest `(device, terminal)` shared by two joins/sets on the same
    /// `(band, net)`, if they overlap: opposite halves of one band are
    /// disjoint, while a whole band overlaps either half when both select a
    /// common pin.
    pub(super) fn shared_pin(
        &self,
        a_of: Of,
        a_pins: Option<&PinFilter>,
        b_of: Of,
        b_pins: Option<&PinFilter>,
        net: &str,
    ) -> Option<(String, String)> {
        if a_of.band != b_of.band {
            return None;
        }
        if matches!(
            (a_of.half, b_of.half),
            (Some(Half::Left), Some(Half::Right)) | (Some(Half::Right), Some(Half::Left))
        ) {
            return None;
        }
        if a_pins.is_some_and(PinFilter::uses_sites) || b_pins.is_some_and(PinFilter::uses_sites) {
            return None;
        }
        let sa = self.selected_pins(a_of, net, a_pins);
        let sb = self.selected_pins(b_of, net, b_pins);
        sa.intersection(&sb).next().cloned()
    }

    /// Checks a join or set of contacts or gate straps (and its `only`/`without`
    /// pin filter, if any). Returns whether all checks succeeded.
    ///
    /// Checks whose contacts or gate straps: a half only of a row whose
    /// pattern has a `|`, and a net that the devices there have such a
    /// terminal on (`gate`: gates, and the row's bulk where it has dummies).
    /// A row of cells' contacts are its instances' ports, on the nets of
    /// their connections, whatever the port, or a subcell's row's its
    /// subcell's pins, on their nets, and it has no gate straps.
    pub(super) fn set(
        &mut self,
        of: Of,
        net: &str,
        gate: bool,
        pins: Option<&PinFilter>,
        range: Span,
    ) -> bool {
        let (pattern, dummies) = match &self.v.thing(of.band).def {
            Def::Row(row) => (&row.pattern, row.dummies),
            Def::Resistors(r) => (&r.pattern, 0),
            Def::Capacitors(c) => (&c.pattern, 0),
            Def::CapacitorUnits(u) => (&u.pattern, 0),
            Def::Diodes(d) => (&d.pattern, 0),
            Def::Cells(_) if gate => {
                self.fail(
                    range,
                    format!(
                        "{} is a row of cells, which has no gate straps: its instances' ports \
                         are its contacts, `contacts(row)`",
                        self.name(of.band)
                    ),
                );
                return false;
            }
            Def::Cells(c) => (&c.pattern, 0),
            _ => return false,
        };
        if of.half.is_some() && pattern.right.is_none() {
            self.fail(
                range,
                format!(
                    "{} has no halves, as its pattern {:?} has no `|`",
                    self.name(of.band),
                    pattern.text
                ),
            );
            return false;
        }
        if let Some(filter) = pins {
            let keyword = filter.kind.word();
            let is_cells = matches!(self.v.thing(of.band).def, Def::Cells(_));
            if filter.key.is_some() && !is_cells {
                self.fail(
                    filter.range,
                    format!(
                        "`{keyword}` selects a named site of a row of cells, not a device row: \
                         {} has no block layout sites",
                        self.name(of.band)
                    ),
                );
                return false;
            }
            if !is_cells && let Some(entry) = filter.pins.iter().find(|p| p.site.is_some()) {
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` uses {}, but {} is a device row and schematic device \
                         terminals have no named sites",
                        entry.code(),
                        self.name(of.band)
                    ),
                );
                return false;
            }
            match &self.v.thing(of.band).def {
                Def::Row(_) => {
                    self.fail(
                        filter.range,
                        format!(
                            "`{keyword}` selects pins of a row of cells or a passive row, not a \
                             row of transistors: {} is a row of transistors",
                            self.name(of.band)
                        ),
                    );
                    return false;
                }
                Def::Cells(c) if c.subcell.is_some() && filter.key.is_none() => {
                    let sub = c.subcell.as_deref().unwrap_or_default();
                    let site_hint = self
                        .subcell_site_keys_hint(sub, net)
                        .map(|keys| format!(" (available site keys on {net:?}: {keys})"))
                        .unwrap_or_default();
                    self.fail(
                        filter.range,
                        format!(
                            "`{keyword}` filters schematic instance pins, not a subcell's row: {} \
                             places private subcell `{sub}`; choose one of its sites by `key` on {} \
                             instead{site_hint}",
                            self.name(of.band),
                            self.name(of.band),
                        ),
                    );
                    return false;
                }
                _ => {}
            }
        }
        let terminals: &[&str] = match (gate, &self.v.thing(of.band).def) {
            (true, _) => &["g"],
            (false, Def::Row(_)) => &["d", "s"],
            (false, Def::Diodes(_)) => &["a", "c"],
            (false, _) => &["a", "b"],
        };
        let cells = matches!(self.v.thing(of.band).def, Def::Cells(_));
        // A diode's terminal in the substrate or the well is its row's
        // body, its tap's rail, and no contact of the row's, as a
        // resistor's body is none: that terminal alone, whatever net its
        // other terminal is on.
        let diode = matches!(self.v.thing(of.band).def, Def::Diodes(_));
        let resistor = matches!(self.v.thing(of.band).def, Def::Resistors(_));
        let exported = matches!(&self.v.thing(of.band).def,
            Def::Cells(c) if c.exports.iter().any(|n| n == net));
        let found = exported
            || pattern.half(of.half).iter().any(|device| {
                let body = if diode { self.facts.body(device) } else { None };
                self.facts.devices.get(device.as_str()).is_some_and(|d| {
                    (cells && d.nets().contains(&net))
                        || terminals
                            .iter()
                            .any(|t| Some(*t) != body && d.net(t) == Some(net))
                        || (gate && dummies > 0 && d.net("b") == Some(net))
                })
            });
        if !found {
            let whose = self.whose(of);
            let what = if gate { "gate strap" } else { "contact" };
            self.fail(range, format!("{whose} has no {what} of {net:?}"));
            return false;
        }
        let Some(filter) = pins else {
            return true;
        };
        let keyword = filter.kind.word();
        let whose = self.whose(of);
        let in_half: BTreeSet<&str> = pattern
            .half(of.half)
            .into_iter()
            .map(String::as_str)
            .collect();
        let in_whole: BTreeSet<&str> = pattern.half(None).into_iter().map(String::as_str).collect();
        if filter.key.is_some() {
            return true;
        }
        let mut ok = true;
        for entry in &filter.pins {
            let pin_name = entry.name();
            if !in_half.contains(entry.device.as_str()) {
                let hint = if of.half.is_some() && in_whole.contains(entry.device.as_str()) {
                    " (it stands in the other half)".to_string()
                } else if let Some((row_id, sub)) =
                    self.intervening_subcell_for_instance(&entry.device)
                {
                    let keys_hint = self
                        .subcell_site_keys_hint(sub, net)
                        .map(|keys| format!(" with site keys {keys}"))
                        .unwrap_or_default();
                    format!(
                        " (instance {:?} is inside private subcell `{sub}` placed in {}; \
                         choose one of that subcell's sites by `key` on {}{keys_hint})",
                        entry.device,
                        self.name(row_id),
                        self.name(row_id)
                    )
                } else {
                    String::new()
                };
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` names {pin_name:?}, but `{}` is not in {whose}{hint}",
                        entry.device
                    ),
                );
                ok = false;
                continue;
            }
            let Some(dev) = self.facts.devices.get(entry.device.as_str()) else {
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` names {pin_name:?}, but `{}` is no device of the schematic",
                        entry.device
                    ),
                );
                ok = false;
                continue;
            };
            let block = dev.kind == crate::facts::DeviceKind::Instance;
            if let Some(why) = entry.kind.mistaken(&pin_name, &entry.device, block) {
                self.fail(entry.range, why);
                ok = false;
                continue;
            }
            if resistor && entry.terminal == "body" && dev.terminals.contains_key("body") {
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` names {pin_name:?}, which is the resistor's body, tied to \
                         its row's tap rail rather than a contact of the row"
                    ),
                );
                ok = false;
                continue;
            }
            if diode && self.facts.body(&entry.device) == Some(entry.terminal.as_str()) {
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` names {pin_name:?}, which is the diode's body, tied to its \
                         row's tap rail rather than a contact of the row"
                    ),
                );
                ok = false;
                continue;
            }
            match dev.net(&entry.terminal) {
                None => {
                    let what = if cells { "port" } else { "terminal" };
                    self.fail(
                        entry.range,
                        format!(
                            "`{keyword}` names {pin_name:?}, but `{}` has no {what} {:?}",
                            entry.device, entry.terminal
                        ),
                    );
                    ok = false;
                }
                Some(_) if !cells && !terminals.contains(&entry.terminal.as_str()) => {
                    self.fail(
                        entry.range,
                        format!(
                            "`{keyword}` names {pin_name:?}, which is no contact terminal of `{}`",
                            entry.device
                        ),
                    );
                    ok = false;
                }
                Some(actual) if actual != net => {
                    self.fail(
                        entry.range,
                        format!(
                            "`{keyword}` names {pin_name:?}, whose net is {actual:?}, not {net:?}"
                        ),
                    );
                    ok = false;
                }
                Some(_) => {}
            }
        }
        if ok
            && filter.kind == PinFilterKind::Without
            && !filter.uses_sites()
            && self.selected_pins(of, net, Some(filter)).is_empty()
        {
            let what = if cells { "pins" } else { "contacts" };
            self.fail(
                filter.range,
                format!("`without` leaves {whose} with no {what} of {net:?}"),
            );
            return false;
        }
        ok
    }

    /// `of` in the diagram's words: its band, or the half of it.
    pub(super) fn whose(&self, of: Of) -> String {
        match of.half {
            None => self.name(of.band),
            Some(Half::Left) => format!("the left half of {}", self.name(of.band)),
            Some(Half::Right) => format!("the right half of {}", self.name(of.band)),
        }
    }

    pub(super) fn contact_set(&mut self, set: &ContactSet) {
        self.set(set.of, &set.net, false, set.pins.as_ref(), set.range);
    }

    /// Checks that `contacts` joins of one wire or strap on the same
    /// `(band, net)` select disjoint schematic pins whenever any of them
    /// narrows pins with `only`/`without`.
    pub(super) fn disjoint_pins(&mut self, contacts: &[&Contacts], what: &str) {
        let mut by_band_net: BTreeMap<(Id, &str), Vec<&Contacts>> = BTreeMap::new();
        for &c in contacts {
            if self.filterable_row(c.of.band) {
                by_band_net
                    .entry((c.of.band, c.net.as_str()))
                    .or_default()
                    .push(c);
            }
        }
        for ((band, net), joins) in by_band_net {
            if joins.len() < 2 || joins.iter().all(|c| c.pins.is_none()) {
                continue;
            }
            let mut seen: Vec<&Contacts> = Vec::new();
            for c in joins {
                let mut dup = None;
                for earlier in &seen {
                    if let Some((dev, term)) = self.shared_pin(
                        earlier.of,
                        earlier.pins.as_ref(),
                        c.of,
                        c.pins.as_ref(),
                        net,
                    ) {
                        dup = Some((dev, term));
                        break;
                    }
                }
                if let Some((dev, term)) = dup {
                    self.fail(
                        c.range,
                        format!(
                            "{what} joins {}'s pin \"{dev}.{term}\" of {net:?} twice: joins that \
                             narrow pins with `only` or `without` must name disjoint pins",
                            self.name(band)
                        ),
                    );
                } else {
                    seen.push(c);
                }
            }
        }
    }

    /// The parts of one set that a wire joins cover the set exactly once, as
    /// a wire takes a set whole (stick_format.md, "Halves"): judged on the
    /// text, each `inner(S, n)` beside its complement `outer(S, -n)`, or
    /// `outer(S, n)` beside `inner(S, -n)`, and each of those whole or
    /// itself parted so. Contacts of the set that the rows place would make
    /// no other split certain at every finger count. Also refuses mixing
    /// `inner`/`outer` with `only`/`without` on one set, and enforces pin
    /// disjointness among filtered joins of one wire.
    pub(super) fn covered(&mut self, wire: &Wire, valid_contacts: &[&Contacts]) {
        let mut mixed_bands: BTreeSet<(Id, &str)> = BTreeSet::new();
        let contacts: Vec<&Contacts> = wire
            .joins
            .iter()
            .flat_map(Item::joins)
            .filter_map(|j| match j {
                Join::Contacts(c) => Some(c),
                _ => None,
            })
            .collect();
        for c in &contacts {
            if c.pins.is_none() {
                continue;
            }
            let has_part = contacts.iter().any(|o| {
                o.of.band == c.of.band
                    && o.net == c.net
                    && !o.parts.is_empty()
                    && !matches!(
                        (o.of.half, c.of.half),
                        (Some(Half::Left), Some(Half::Right))
                            | (Some(Half::Right), Some(Half::Left))
                    )
            });
            if has_part {
                mixed_bands.insert((c.of.band, c.net.as_str()));
                self.fail(
                    c.range,
                    format!(
                        "this wire mixes `inner`/`outer` and `only`/`without` on {}'s contacts \
                         of {:?}: split one set by position (`inner`/`outer`) or by pin name \
                         (`only`/`without`), not both",
                        self.whose(c.of),
                        c.net
                    ),
                );
            }
        }
        let mut sets: BTreeMap<(Of, &str, bool), Vec<PartJoin>> = BTreeMap::new();
        for join in wire.joins.iter().flat_map(Item::joins) {
            let (of, net, gate, parts, range) = match join {
                Join::Contacts(c) => (c.of, c.net.as_str(), false, &c.parts, c.range),
                Join::Gate(g) => (g.of, g.net.as_str(), true, &g.parts, g.range),
                Join::Via(_) | Join::End(_) => continue,
            };
            if !gate && mixed_bands.contains(&(of.band, net)) {
                continue;
            }
            sets.entry((of, net, gate))
                .or_default()
                .push((parts.as_slice(), range));
        }
        for ((of, net, gate), joins) in sets {
            if joins.iter().all(|(parts, _)| parts.is_empty()) {
                continue;
            }
            if let Err((range, why)) = cover(&joins, 0) {
                let whose = self.whose(of);
                let what = if gate { "gate straps" } else { "contacts" };
                self.fail(
                    range,
                    format!(
                        "the parts of {whose}'s {what} of {net:?} that this wire joins don't \
                         cover them exactly once: {why}; a wire takes a set whole, so a part's \
                         join is written beside its complement's, `outer(S, n)` beside \
                         `inner(S, -n)`"
                    ),
                );
            }
        }
        let unmixed: Vec<&Contacts> = valid_contacts
            .iter()
            .copied()
            .filter(|c| !mixed_bands.contains(&(c.of.band, c.net.as_str())))
            .collect();
        self.disjoint_pins(&unmixed, "this wire");
    }
}

/// A wire's join on a set: its parts, none where it takes the set whole,
/// and its place.
type PartJoin<'v> = (&'v [Part], Span);

/// Whether `joins`, each a wire's join on parts of one set, the words from
/// `depth` on, cover what the words before `depth` leave exactly once: one
/// join with no word left, or two groups, by their word at `depth`, of a
/// part and its complement, `inner(S, n)` and `outer(S, -n)`, each of which
/// covers its part. Else where and why not.
fn cover(joins: &[PartJoin], depth: usize) -> Result<(), (Span, String)> {
    if let [(parts, _)] = joins
        && parts.len() == depth
    {
        return Ok(());
    }
    if let Some((_, range)) = joins.iter().find(|(parts, _)| parts.len() == depth) {
        return Err((
            *range,
            "this join takes what another part beside it takes too".to_string(),
        ));
    }
    let mut groups: BTreeMap<(PartEnd, i64), Vec<PartJoin>> = BTreeMap::new();
    for &(parts, range) in joins {
        let part = parts[depth];
        groups
            .entry((part.end, part.n))
            .or_default()
            .push((parts, range));
    }
    let keys: Vec<(PartEnd, i64)> = groups.keys().copied().collect();
    let complement = |(end, n): (PartEnd, i64)| n.checked_neg().map(|n| (end.other(), n));
    match keys.as_slice() {
        [key] => {
            let part = groups[key][0].0[depth];
            let rest = match complement(*key) {
                Some((end, n)) => format!("`{}(..., {n})`", end.word()),
                None => "which no count can name".to_string(),
            };
            Err((
                part.range,
                format!(
                    "`{}` takes {} of what it is given, and no join of this wire takes the \
                     rest, {rest}",
                    part.end.word(),
                    part.words()
                ),
            ))
        }
        [a, b] if complement(*a) == Some(*b) => {
            for group in groups.values() {
                cover(group, depth + 1)?;
            }
            Ok(())
        }
        _ => {
            let part = groups[&keys[1]][0].0[depth];
            Err((
                part.range,
                format!(
                    "`{}` takes {} of what it is given, which is no complement of another \
                     part beside it, so the parts overlap or leave contacts out",
                    part.end.word(),
                    part.words()
                ),
            ))
        }
    }
}
