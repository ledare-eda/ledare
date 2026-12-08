// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where a variant's things stand, as the expansion reads them: each line's
//! frame and place among its frame's lines, top to bottom, a row's and a
//! row of cells' own tracks around it; each column's place in its frame's
//! `columns`; and each band's ends there.
//!
//! The place of a line orders a column's joins within a frame. Between the
//! lines of two frames, which stand side by side, nothing here orders them:
//! the diagram states it ([`crate::expand`]'s `column_order`).

use std::collections::{BTreeMap, BTreeSet};

use stick_frontend::variant::{ColumnsEntry, Def, Id, Side, Variant};

/// A place left to right: a frame's index among the frames, then an index
/// in its `columns`.
pub type X = (usize, usize);

/// Where a variant's lines and columns stand.
pub struct Lines {
    /// Each frame's lines, top to bottom, a row's and a row of cells' own
    /// tracks around it.
    pub frames: Vec<Vec<Id>>,
    /// Each line, a band or a track, by its frame and its place among its
    /// frame's lines, top to bottom, a row's own tracks around it, and a row
    /// of cells'; a row of resistors' or of a diode's body at its row's.
    pub at: BTreeMap<Id, (usize, usize)>,
    /// Each column's place.
    pub column: BTreeMap<Id, X>,
    /// Each band's ends: the places of its `left_end` and its `right_end`.
    pub ends: BTreeMap<Id, (X, X)>,
    /// Of a row of resistors' or of a diode's body, the row.
    pub body: BTreeMap<Id, Id>,
    /// The passive-row body rails that stand above their row (`tap = "up"`).
    pub body_up: BTreeSet<Id>,
}

impl Lines {
    /// Where the things of `variant` stand.
    pub fn new(variant: &Variant) -> Lines {
        let mut lines = Lines {
            frames: Vec::new(),
            at: BTreeMap::new(),
            column: BTreeMap::new(),
            ends: BTreeMap::new(),
            body: BTreeMap::new(),
            body_up: BTreeSet::new(),
        };
        for (f, &frame) in variant.frames.iter().enumerate() {
            let frame = variant.frame(frame);
            let mut list = Vec::new();
            for &id in &frame.rows {
                match &variant.thing(id).def {
                    Def::Row(row) => {
                        list.extend(&row.above);
                        list.push(id);
                        list.extend(&row.below);
                    }
                    Def::Cells(row) => {
                        list.extend(&row.above);
                        list.push(id);
                        list.extend(&row.below);
                    }
                    Def::Resistors(row) => {
                        lines.body.insert(row.body, id);
                        if row.tap == Side::Up {
                            lines.body_up.insert(row.body);
                        }
                        list.push(id);
                    }
                    Def::Diodes(row) => {
                        lines.body.insert(row.body, id);
                        list.push(id);
                    }
                    _ => list.push(id),
                }
            }
            for (at, &id) in list.iter().enumerate() {
                lines.at.insert(id, (f, at));
            }
            lines.frames.push(list);
            let mut lefts = BTreeMap::new();
            for (at, entry) in frame.columns.iter().enumerate() {
                match entry {
                    ColumnsEntry::Column(id) => {
                        lines.column.insert(*id, (f, at));
                    }
                    ColumnsEntry::LeftEnd(bands) => {
                        for band in bands {
                            lefts.insert(*band, (f, at));
                        }
                    }
                    ColumnsEntry::RightEnd(bands) => {
                        for band in bands {
                            if let Some(&left) = lefts.get(band) {
                                lines.ends.insert(*band, (left, (f, at)));
                            }
                        }
                    }
                }
            }
        }
        // A body stands at its row's line.
        let bodies: Vec<(Id, Id)> = lines.body.iter().map(|(&b, &r)| (b, r)).collect();
        for (body, row) in bodies {
            if let Some(&at) = lines.at.get(&row) {
                lines.at.insert(body, at);
            }
        }
        lines
    }

    /// Where `line` stands top to bottom: its frame, its place among the
    /// frame's lines, and 0 for an upper passive-row body (`tap = "up"`),
    /// 1 for a non-body line, and 2 for a lower passive-row body
    /// (`tap = "down"` or a diode's body); `None` for no line.
    pub fn height(&self, line: Id) -> Option<(usize, usize, usize)> {
        let (f, at) = self.at.get(&line).copied()?;
        let sub = if self.body_up.contains(&line) {
            0
        } else if self.body.contains_key(&line) {
            2
        } else {
            1
        };
        Some((f, at, sub))
    }

    /// The band that stands at `line`: a body's row, else the line itself.
    pub fn band(&self, line: Id) -> Id {
        self.body.get(&line).copied().unwrap_or(line)
    }
}
