// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Row classification: maps placed rows to [`RowKind`] from declarations when
//! available, falling back to inspecting contacts and rails.

use std::collections::BTreeMap;

use placed_rust_proto::ledare::rows::{Row, Rows, contact};
use placement_rust_proto::ledare::rows::{Declarations, declared_row};

use super::RowKind;

/// Infers each row's [`RowKind`] from `declarations` when available, falling
/// back to inspecting the placed `Rows` contacts and rails.
#[must_use]
pub fn classify_rows(
    rows: &Rows,
    declarations: Option<&Declarations>,
) -> BTreeMap<String, RowKind> {
    let mut kinds: BTreeMap<String, RowKind> = BTreeMap::new();
    if let Some(decl) = declarations {
        for frame in &decl.frames {
            for row in &frame.rows {
                match &row.row {
                    Some(declared_row::Row::Transistors(t)) => {
                        kinds.insert(t.name.clone(), RowKind::Transistors);
                    }
                    Some(declared_row::Row::Taps(t)) => {
                        kinds.insert(t.name.clone(), RowKind::Taps);
                    }
                    Some(declared_row::Row::Resistors(r)) => {
                        if let Some(name) = value_str(r.name.as_option()) {
                            kinds.insert(name, RowKind::Resistors);
                        }
                    }
                    Some(declared_row::Row::Capacitors(c)) => {
                        if let Some(name) = value_str(c.name.as_option()) {
                            kinds.insert(name, RowKind::Capacitors);
                        }
                    }
                    Some(declared_row::Row::Diodes(d)) => {
                        if let Some(name) = value_str(d.name.as_option()) {
                            kinds.insert(name, RowKind::Diodes);
                        }
                    }
                    Some(declared_row::Row::CapacitorUnits(cu)) => {
                        if let Some(name) = value_str(cu.name.as_option()) {
                            kinds.insert(name, RowKind::CapacitorUnits);
                        }
                    }
                    Some(declared_row::Row::Instances(inst)) => {
                        if let Some(name) = value_str(inst.name.as_option()) {
                            kinds.insert(name, RowKind::Instances);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    for row in &rows.rows {
        kinds
            .entry(row.name.clone())
            .or_insert_with(|| infer_row_kind(row));
    }
    kinds
}

fn value_str(v: Option<&placement_rust_proto::ledare::rows::Value>) -> Option<String> {
    match v?.value.as_ref()? {
        placement_rust_proto::ledare::rows::value::Value::Str(s) => Some(s.clone()),
        _ => None,
    }
}

fn infer_row_kind(row: &Row) -> RowKind {
    let has_gate = row
        .contacts
        .iter()
        .any(|c| c.kind.as_known() == Some(contact::Kind::GATE));
    let has_sd = row
        .contacts
        .iter()
        .any(|c| c.kind.as_known() == Some(contact::Kind::SD));
    if has_gate || has_sd {
        return RowKind::Transistors;
    }
    if row.rail.is_set() && row.contacts.is_empty() {
        return RowKind::Taps;
    }
    if row
        .contacts
        .iter()
        .any(|c| c.kind.as_known() == Some(contact::Kind::RAIL))
    {
        return RowKind::Instances;
    }
    if row
        .contacts
        .iter()
        .any(|c| c.kind.as_known() == Some(contact::Kind::TERMINAL))
    {
        return RowKind::Capacitors;
    }
    RowKind::Unknown
}

#[cfg(test)]
mod tests {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::Shape;
    use placed_rust_proto::ledare::rows::{Contact, Row, Rows, contact};

    use super::{RowKind, classify_rows};
    use crate::logical::LogicalRow;

    #[test]
    fn infers_row_kind_from_contacts_and_rail() {
        let rows = Rows {
            rows: vec![
                Row {
                    name: "mos".to_owned(),
                    contacts: vec![Contact {
                        kind: EnumValue::from(contact::Kind::GATE),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Row {
                    name: "tap".to_owned(),
                    rail: MessageField::some(Contact {
                        name: "vss_rail".to_owned(),
                        shape: MessageField::some(Shape::default()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                Row {
                    name: "cap".to_owned(),
                    contacts: vec![Contact {
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Row {
                    name: "empty".to_owned(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let kinds = classify_rows(&rows, None);
        assert_eq!(kinds["mos"], RowKind::Transistors);
        assert_eq!(kinds["tap"], RowKind::Taps);
        assert_eq!(kinds["cap"], RowKind::Capacitors);
        assert_eq!(kinds["empty"], RowKind::Unknown);
    }

    #[test]
    fn logical_row_map_x_interpolates_and_clamps() {
        let row = LogicalRow {
            name: "r".to_owned(),
            frame: String::new(),
            kind: RowKind::Transistors,
            rail: false,
            x0: -10.0,
            y0: 0.0,
            x1: 30.0,
            y1: 20.0,
            pinned: false,
            owned_tracks: Vec::new(),
            gap_above: None,
            gap_below: None,
            unordered_cols: Vec::new(),
            held_by: Vec::new(),
            left_open: Vec::new(),
            x_anchors: vec![(0.0, -10.0), (100.0, 10.0), (300.0, 30.0)],
        };
        assert_eq!(row.map_x(-50.0), -10.0);
        assert_eq!(row.map_x(50.0), 0.0);
        assert_eq!(row.map_x(200.0), 20.0);
        assert_eq!(row.map_x(500.0), 30.0);
    }
}
