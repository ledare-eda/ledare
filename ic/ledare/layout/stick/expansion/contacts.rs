//! The placed rows as the expansion reads them (proposals/stick_blocks.md,
//! "Contacts"): each row by its name, which is its band's label, as step 1's
//! declarations name it, of a row its contacts of a kind and a net, in a
//! half or all of them, left to right, and its objects by their role, its
//! bound and its rail, which orders name.
//!
//! It selects by row, kind, net and order, and never reads a name's
//! spelling, as the lowering reads none (proposals/lowering.md, "Names are
//! the clients' keys"): the rows' crate names a contact
//! `{row}.{net}.{gate|sd}.{i}` and a passive device's terminal
//! `{row}.{device}.{a|b}` (rows/native.rs), neither of which is taken apart
//! here.

use std::collections::BTreeMap;

use cell_rust_proto::ledare::Rect;
use placed_rust_proto::ledare::rows::{Contact, Object, Row, Rows, contact::Kind, object::Role};
use stick_frontend::variant::Half;

/// The placed rows, by name, the axis of each frame, and each row's
/// objects by their role.
pub struct Placed<'a> {
    rows: BTreeMap<&'a str, &'a Row>,
    axes: BTreeMap<&'a str, i64>,
    objects: BTreeMap<(&'a str, i32), &'a Object>,
}

impl<'a> Placed<'a> {
    /// The rows of `rows`, the placement's `Rows`.
    pub fn new(rows: &'a Rows) -> Placed<'a> {
        Placed {
            rows: rows.rows.iter().map(|r| (r.name.as_str(), r)).collect(),
            axes: rows
                .frames
                .iter()
                .map(|f| (f.name.as_str(), f.offset))
                .collect(),
            objects: rows
                .objects
                .iter()
                .filter(|o| !o.row.is_empty() && o.role.as_known() != Some(Role::NONE))
                .map(|o| ((o.row.as_str(), o.role.to_i32()), o))
                .collect(),
        }
    }

    /// The object of `role` of the row named `row`: its bound, which stands
    /// for the row's own layers, or its tap's rail, as the rows name them,
    /// selected by row and role (`Object.row`, `Object.role`).
    pub fn object(&self, row: &str, role: Role) -> Option<&'a Object> {
        self.objects.get(&(row, role as i32)).copied()
    }

    /// The row named `name`, if one is placed.
    pub fn row(&self, name: &str) -> Option<&'a Row> {
        self.rows.get(name).copied()
    }

    /// The x of the axis of `row`'s frame: a frame's rows stand about x = 0
    /// of its own coordinates (decisions/authored_routing.md, "Frames of
    /// rows stand side by side, ..."), which the frame's offset moves; 0
    /// where one frame is placed, which has none.
    pub fn axis(&self, row: &Row) -> i64 {
        self.axes.get(row.frame.as_str()).copied().unwrap_or(0)
    }

    /// `row`'s contacts of `kind` on `net`, left to right, in `half` or all
    /// of them. A half holds the contacts whose window lies on its side of
    /// the frame's axis, and both halves hold one whose window meets it.
    pub fn select(
        &self,
        row: &'a Row,
        kind: Kind,
        net: &str,
        half: Option<Half>,
    ) -> Vec<&'a Contact> {
        let axis = self.axis(row);
        let mut found: Vec<&Contact> = row
            .contacts
            .iter()
            .filter(|c| c.kind.as_known() == Some(kind) && net_of(c) == net)
            .filter(|c| {
                let w = window(c);
                match half {
                    None => true,
                    Some(Half::Left) => w.x0 <= axis,
                    Some(Half::Right) => w.x1 >= axis,
                }
            })
            .collect();
        found.sort_by_key(|c| {
            let w = window(c);
            w.x0 + w.x1
        });
        found
    }
}

/// A contact's net.
pub fn net_of(contact: &Contact) -> &str {
    contact.shape.as_option().map_or("", |s| s.net.as_str())
}

/// A contact's layer: "m1" for a transistor's contacts, a terminal's metal
/// for a passive device's.
pub fn layer_of(contact: &Contact) -> &str {
    contact.shape.as_option().map_or("", |s| s.layer.as_str())
}

/// A contact's window: a transistor contact's fixed-x window, a passive
/// device's terminal's metal.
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
