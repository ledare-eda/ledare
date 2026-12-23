// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The placed rows as the expansion reads them (proposals/done/stick_blocks.md,
//! "Contacts"): each row by its name, which is its band's label, as step 1's
//! declarations name it, of a row its contacts of some kinds and a net, in
//! a half or all of them, left to right, and of a half the part that
//! `inner` and `outer` take, and its objects by their role, its bound and
//! its rail, and each contact's support, which orders name.
//!
//! It selects by row, kind, net, order and (when narrowed by `only`/`without`)
//! structured `Contact.device`/`Contact.terminal`, and never takes a name
//! apart, as the lowering takes none apart (proposals/done/lowering.md, "Names
//! are the clients' keys"): the rows' crate names a contact
//! `{row}.{net}.{gate|sd}.{i}`, a passive device's terminal
//! `{row}.{device}.{a|b}` and a cell's pin `{row}.{instance}.{port}[.{k}]`
//! (rows/native/records.rs), none of which is read here. The one name that it
//! spells is a contact's support's, `native.{contact}`, which the rows'
//! crate writes and the lowering reads by that spelling (`Contact::obstacle`
//! in rows/native.rs and in routing/lowering/values/lowered_rows.rs).

use std::collections::BTreeMap;

use cell_rust_proto::ledare::Rect;
use placed_rust_proto::ledare::rows::{
    Contact, Object, PlacedInstance, Row, Rows, contact::Kind, object::Role,
};
use rows::declarations::{FilterScope, SiteCandidate, resolve_pin_site_filter};
use stick_frontend::variant::{Half, Part, PinFilter};

/// The placed rows, by name, the axis of each frame, and each row's
/// objects by their role.
pub struct Placed<'a> {
    rows: BTreeMap<&'a str, &'a Row>,
    /// The rows in their order, whose regions drawn without a contact a
    /// refusal of a join on such a region's net names ([`Placed::uncontacted`]).
    order: &'a [Row],
    axes: BTreeMap<&'a str, i64>,
    objects: BTreeMap<(&'a str, i32), &'a Object>,
    /// Each row's contacts' supports (`Role::SUPPORT`), of which a row has
    /// one for each contact, by name.
    supports: BTreeMap<&'a str, &'a Object>,
}

impl<'a> Placed<'a> {
    /// The rows of `rows`, the placement's `Rows`.
    pub fn new(rows: &'a Rows) -> Placed<'a> {
        Placed {
            rows: rows.rows.iter().map(|r| (r.name.as_str(), r)).collect(),
            order: &rows.rows,
            axes: rows
                .frames
                .iter()
                .map(|f| (f.name.as_str(), f.offset))
                .collect(),
            objects: rows
                .objects
                .iter()
                .filter(|o| {
                    !o.row.is_empty()
                        && !matches!(o.role.as_known(), Some(Role::NONE | Role::SUPPORT))
                })
                .map(|o| ((o.row.as_str(), o.role.to_i32()), o))
                .collect(),
            supports: rows
                .objects
                .iter()
                .filter(|o| o.role.as_known() == Some(Role::SUPPORT))
                .map(|o| (o.name.as_str(), o))
                .collect(),
        }
    }

    /// The support of `contact`, a contact of the row named `row`: the
    /// object that stands for what holds it up, on every layer, which an
    /// order keeps other metal from, the one of its row and its role
    /// (`Role::SUPPORT`) that is named after it, `native.{contact}`, as
    /// the rows' crate names it and the lowering reads it; `None` where the
    /// rows place no such object. By its name, not its rectangle: two pins
    /// of one port of a cell may stand at one place on two metals, on one
    /// net (`{row}.{instance}.{port}.0` and `.1`), and their supports then
    /// differ in their names alone.
    pub fn support(&self, row: &str, contact: &Contact) -> Option<&'a Object> {
        let name = format!("native.{}", contact.name);
        self.supports
            .get(name.as_str())
            .copied()
            .filter(|o| o.row == row)
    }

    /// The support named `name`, `native.{contact}`, whatever its row: a
    /// row of cells' pin's, whose rectangle is the pin's terminal.
    pub fn support_named(&self, name: &str) -> Option<&'a Object> {
        self.supports.get(name).copied()
    }

    /// The object of `role` of the row named `row`: its bound, which stands
    /// for the row's own layers, or its tap's rail, as the rows name them,
    /// selected by row and role (`Object.row`, `Object.role`).
    pub fn object(&self, row: &str, role: Role) -> Option<&'a Object> {
        self.objects.get(&(row, role as i32)).copied()
    }

    /// What a join of `net` on the row named `row`, `join` in the diagram's
    /// words, says where the rows draw `net`'s shared region without a
    /// contact, that row or another (`rows::uncontacted::refusal`); None
    /// where no row draws it so.
    pub fn uncontacted(&self, row: &str, net: &str, join: &str) -> Option<String> {
        rows::uncontacted::refusal(self.order, row, net, join)
    }

    /// The row named `name`, if one is placed.
    pub fn row(&self, name: &str) -> Option<&'a Row> {
        self.rows.get(name).copied()
    }

    /// The x of the axis of `row`'s frame: a frame's rows stand about x = 0
    /// of its own coordinates (decisions/routing.md, "Frames of
    /// rows stand side by side, ..."), which the frame's offset moves; 0
    /// where one frame is placed, which has none.
    pub fn axis(&self, row: &Row) -> i64 {
        self.axes.get(row.frame.as_str()).copied().unwrap_or(0)
    }

    /// `row`'s contacts of any of `kinds` on `net`, left to right, in
    /// `half` or all of them, narrowed by `pins` (`only`/`without`/`only_sites`/
    /// `without_sites`) when given: a row of cells' pins are its terminals and
    /// its rails together. A half holds the contacts whose window lies on its
    /// side of the frame's axis, and both halves hold one whose window meets it.
    pub fn select(
        &self,
        row: &'a Row,
        kinds: &[Kind],
        net: &str,
        half: Option<Half>,
        pins: Option<&PinFilter>,
    ) -> Vec<&'a Contact> {
        self.select_checked(row, kinds, net, half, pins, false)
            .unwrap_or_default()
    }

    /// Like [`Self::select`], enforcing full pin and site filter semantics
    /// (default exclusion of `optional_sites`, `site(pin, key = key)` resolution,
    /// `only_sites`/`without_sites` expansion, stale-key/optional-in-without/
    /// overlap/empty-result diagnostics) and returning `Err(message)` on
    /// filter violations.
    pub fn select_checked(
        &self,
        row: &'a Row,
        kinds: &[Kind],
        net: &str,
        half: Option<Half>,
        pins: Option<&PinFilter>,
        is_device_row: bool,
    ) -> Result<Vec<&'a Contact>, String> {
        let axis = self.axis(row);
        let mut raw: Vec<&'a Contact> = row
            .contacts
            .iter()
            .filter(|c| c.kind.as_known().is_some_and(|k| kinds.contains(&k)) && net_of(c) == net)
            .filter(|c| {
                let w = window(c);
                match half {
                    None => true,
                    Some(Half::Left) => w.x0 <= axis,
                    Some(Half::Right) => w.x1 >= axis,
                }
            })
            .collect();
        raw.sort_by_key(|c| {
            let w = window(c);
            w.x0 + w.x1
        });
        if raw.is_empty() {
            return Ok(Vec::new());
        }
        // Fast path for legacy device/unchecked contacts with no site-level
        // filtering and no checked optional sites: preserve exact behavior.
        let has_checked = raw.iter().any(|c| c.checked_site);
        if !has_checked && !pins.is_some_and(PinFilter::uses_sites) {
            if let Some(f) = pins {
                raw.retain(|c| f.matches(&c.device, &c.terminal));
            }
            return Ok(raw);
        }
        let candidates: Vec<SiteCandidate<'_>> = raw
            .iter()
            .enumerate()
            .map(|(index, c)| SiteCandidate {
                index,
                device: c.device.as_str(),
                terminal: c.terminal.as_str(),
                site_key: c.site_key.as_str(),
                optional_site: c.optional_site,
                checked_site: c.checked_site,
            })
            .collect();
        let scope = RowScope {
            row,
            half,
            axis,
            is_device_row,
        };
        let rows_filter = pins.map(PinFilter::to_rows);
        let indices =
            resolve_pin_site_filter(&candidates, net, rows_filter.as_ref(), &scope, false)?;
        Ok(indices.into_iter().map(|i| raw[i]).collect())
    }

    /// Number of default (non-optional) checked sites on `(device, terminal)`
    /// in `row` (and `half`, if given), or `0` if unchecked/device contacts.
    pub fn default_site_count(
        &self,
        row: &Row,
        kinds: &[Kind],
        net: &str,
        half: Option<Half>,
        device: &str,
        terminal: &str,
    ) -> u32 {
        let axis = self.axis(row);
        let count = row
            .contacts
            .iter()
            .filter(|c| {
                c.checked_site
                    && !c.optional_site
                    && c.device == device
                    && c.terminal == terminal
                    && c.kind.as_known().is_some_and(|k| kinds.contains(&k))
                    && net_of(c) == net
            })
            .filter(|c| {
                let w = window(c);
                match half {
                    None => true,
                    Some(Half::Left) => w.x0 <= axis,
                    Some(Half::Right) => w.x1 >= axis,
                }
            })
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// Find the placed instance metadata for `instance` across all placed rows,
    /// returning `(row, placed_instance)`.
    pub fn placed_instance(&self, instance: &str) -> Option<(&'a Row, &'a PlacedInstance)> {
        for row in self.order {
            if let Some(inst) = row.placed_instances.iter().find(|p| p.instance == instance) {
                return Some((row, inst));
            }
        }
        None
    }

    /// Find the placed row containing schematic instance `instance` (searching
    /// `placed_instances` first, then `contacts`).
    pub fn row_of_instance(&self, instance: &str) -> Option<&'a Row> {
        if let Some((row, _)) = self.placed_instance(instance) {
            return Some(row);
        }
        self.order
            .iter()
            .find(|r| r.contacts.iter().any(|c| c.device == instance))
    }

    /// Select one placed contact for `site(pin("X1.vdd"))` or `site(pin("X1.vdd"), key = "key")`
    /// on `row`.
    pub fn select_child_site(
        &self,
        row: &'a Row,
        device: &str,
        terminal: &str,
        site_key: Option<&str>,
        context: &str,
    ) -> Result<&'a Contact, String> {
        let matches: Vec<&'a Contact> = row
            .contacts
            .iter()
            .filter(|c| {
                c.device == device
                    && c.terminal == terminal
                    && matches!(c.kind.as_known(), Some(Kind::TERMINAL | Kind::RAIL))
            })
            .collect();
        if matches.is_empty() {
            return Err(format!(
                "{context}: instance `{device}` port `{terminal}` has no placed contacts in row \
                 `{}`",
                row.name
            ));
        }
        let available = || -> String {
            let keys: Vec<String> = matches
                .iter()
                .map(|c| {
                    if c.site_key.is_empty() {
                        "<unnamed>".to_string()
                    } else {
                        format!("{:?}", c.site_key)
                    }
                })
                .collect();
            keys.join(", ")
        };
        match site_key {
            Some(key) => {
                let exact: Vec<&'a Contact> = matches
                    .iter()
                    .copied()
                    .filter(|c| c.site_key == key)
                    .collect();
                match exact.as_slice() {
                    [only] => Ok(*only),
                    [] => Err(format!(
                        "{context}: `site(pin(\"{device}.{terminal}\"), key = {key:?})` names unknown site \
                         {key:?} on `{device}.{terminal}` (available sites: {})",
                        available()
                    )),
                    _ => Err(format!(
                        "{context}: `site(pin(\"{device}.{terminal}\"), key = {key:?})` matched multiple \
                         contacts"
                    )),
                }
            }
            None => match matches.as_slice() {
                [only] if only.site_key.is_empty() || !only.checked_site => Ok(*only),
                [only] => Err(format!(
                    "{context}: `site(pin(\"{device}.{terminal}\"))` expects an unnamed site, but \
                     `{device}.{terminal}` has named site {:?}: write \
                     `site(pin(\"{device}.{terminal}\"), key = {:?})`",
                    only.site_key, only.site_key
                )),
                _ => Err(format!(
                    "{context}: `site(pin(\"{device}.{terminal}\"))` is ambiguous across {} sites ({}); \
                     name one explicitly with `site(pin(\"{device}.{terminal}\"), key = \"<site>\")`",
                    matches.len(),
                    available()
                )),
            },
        }
    }
}

/// Scope context for [`resolve_pin_site_filter`] backed by a placed [`Row`].
struct RowScope<'a> {
    row: &'a Row,
    half: Option<Half>,
    axis: i64,
    is_device_row: bool,
}

impl RowScope<'_> {
    fn in_half(&self, c: &Contact) -> bool {
        let w = window(c);
        match self.half {
            None => true,
            Some(Half::Left) => w.x0 <= self.axis,
            Some(Half::Right) => w.x1 >= self.axis,
        }
    }
}

impl FilterScope for RowScope<'_> {
    fn scope_name(&self) -> String {
        match self.half {
            None => format!("row {}", self.row.name),
            Some(Half::Left) => format!("the left half of row {}", self.row.name),
            Some(Half::Right) => format!("the right half of row {}", self.row.name),
        }
    }

    fn is_device_row(&self) -> bool {
        self.is_device_row
    }

    fn has_device(&self, device: &str) -> bool {
        self.row
            .contacts
            .iter()
            .any(|c| c.device == device && self.in_half(c))
            || self
                .row
                .placed_instances
                .iter()
                .any(|p| p.instance == device)
    }

    fn pin_nets(&self, device: &str, terminal: &str) -> Vec<&str> {
        let mut nets: Vec<&str> = Vec::new();
        for c in &self.row.contacts {
            if c.device == device && c.terminal == terminal && self.in_half(c) {
                let n = net_of(c);
                if !n.is_empty() && !nets.contains(&n) {
                    nets.push(n);
                }
            }
        }
        if nets.is_empty()
            && let Some(inst) = self
                .row
                .placed_instances
                .iter()
                .find(|p| p.instance == device)
            && let Some(port) = inst.ports.iter().find(|p| p.name == terminal)
            && !port.parent_net.is_empty()
        {
            nets.push(port.parent_net.as_str());
        }
        nets
    }
}

/// Of `members`, a half's contacts left to right as the rows place them,
/// those that `parts` take (stick_format.md, "Halves"), each part of what
/// the one before leaves, counted from the frame's axis: the right end of
/// a left half, the left end of a right half. Left to right; or the first
/// part that takes more than it is given, with how many it is given.
pub fn part<'c>(
    members: &[&'c Contact],
    half: Half,
    parts: &[Part],
) -> Result<Vec<&'c Contact>, (Part, usize)> {
    // Nearest the axis first.
    let mut taken: Vec<&Contact> = match half {
        Half::Left => members.iter().rev().copied().collect(),
        Half::Right => members.to_vec(),
    };
    for part in parts {
        taken = part.take(&taken).ok_or((*part, taken.len()))?;
    }
    if half == Half::Left {
        taken.reverse();
    }
    Ok(taken)
}

/// A contact's net.
pub fn net_of(contact: &Contact) -> &str {
    contact.shape.as_option().map_or("", |s| s.net.as_str())
}

/// A contact's layer: "m1" for a transistor's contacts, a terminal's metal
/// for a passive device's, a pin's metal for a cell's.
pub fn layer_of(contact: &Contact) -> &str {
    contact.shape.as_option().map_or("", |s| s.layer.as_str())
}

/// A contact's window: a transistor contact's fixed-x window, a passive
/// device's terminal's metal, a cell's pin's metal.
pub fn window(contact: &Contact) -> Rect {
    contact
        .shape
        .as_option()
        .and_then(|s| s.rect.as_option())
        .cloned()
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "contacts_tests.rs"]
mod tests;
