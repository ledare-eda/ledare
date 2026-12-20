// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' declarations of a stick diagram in a variant, as the message
//! that the rows' placement reads (rows/declarations.proto's
//! `Declarations`), written as Python's `place_rows` and `place_frames`
//! write theirs (proposals/done/stick_blocks.md, step 1).
//!
//! - The frames stand left to right, in the order of the layout's
//!   `frames`. A layout of one frame is `place_rows`'s: one frame of no
//!   name, with no gaps between frames and no alignment. A layout of more
//!   is `place_frames`'s, each frame named by its label, or, as a diagram
//!   labels a frame only where a statement names it, by its top labelled
//!   band's label where it has none: never by a count. Two frames of one
//!   name, or a frame without a label or a labelled band, are refused.
//! - A frame's rows are its bands from the top down: a `row` is a row of
//!   transistors (`row(...)`), a `rail` a row of taps (`tap(...)`), whose
//!   `width` is the tap's `rail_width`, a `resistors` a row of resistors
//!   (`resistors(...)`), whose `turned`'s half turns are its `flipped`
//!   and its quarter turns its `turned`, and whose `body` is its own tap,
//!   which is no row of its own and states none of a tap row's options, as
//!   the front end refuses them, a `capacitors` a row of one capacitor
//!   (`capacitors(...)`), with the side of its contacts and its turn, a
//!   `capacitor_units` a row of capacitor units
//!   (`capacitor_units(...)`, declarations.proto's `CapacitorUnits`), its
//!   places, its halves, its legs' side and its capacitors' turns, a
//!   `diodes` a row of one diode (declarations.proto's `Diodes`), whose
//!   `body` is its own tap, as a row of resistors' is, and
//!   a `cells` a row of
//!   cells (`instances(...)`, declarations.proto's `Instances`: Stick's
//!   word is `cells`, the crates' `CellRow` being a row of transistors or
//!   of taps), its halves, the instances that it mirrors and each turn,
//!   in the order written. Tracks are no rows, a row of cells' own
//!   neither. A row and a rail are named by their labels, "" where they
//!   have none, as Python's are where no `name` is given.
//! - A rail whose `ring` names another is the bottom of a guard ring whose
//!   top is that rail, as `ring(...)` makes it: both taps state the ring,
//!   named by the top rail's label, which every ring has, as `ring` names
//!   it, and the ring that it surrounds, as the rows' crate finds it.
//! - `least_gap(a, b, n)` is a gap at least `n` nm (`at_least(n)`), and
//!   `exact_gap(a, b, n)` one of `n` nm, between two neighbouring bands of
//!   a frame or two neighbouring frames. Where a frame states a gap, every
//!   gap of it that none states is `auto`, at least 0 nm; where it states
//!   none, it has no gaps, which the placement reads as every one `auto`.
//!   The gaps between the frames are so too.
//! - Frames side by side are aligned as `align` says, "top" or "bottom";
//!   where it is left out, at the rails that the layout's straps join
//!   across the frames, directly or through each other, which are one
//!   group of one rail of each frame, named left to right as the rows'
//!   placement names them (`align=("ground", "rz")`): a row of resistors'
//!   or of a diode's body by the row's name. Straps that join separate groups, or a group
//!   of more or fewer rails than one of each frame, are refused, as
//!   `place_frames` aligns at one tuple.
//! - Each row has its `source`, the diagram's file and the line where its
//!   definition starts, "mirror_bank.stk:12", a passive row's too.
//! - Each `meet(a, b)` is a `Meet` of the layout's (`Declarations.meets`),
//!   in the order written: each set its row's label, its half and its net,
//!   and the meet's source the line where it starts. The rows' placement
//!   moves `b`'s row, or its half with its image, under `a`'s pins.
//! - Each `line_up(a, b)` is a `LineUp` of the layout's
//!   (`Declarations.line_ups`), in the order written, its sets and its
//!   source as a meet's. The rows' placement moves `b`'s row, or its half
//!   with its image, so that the middle of its pins stands at the middle of
//!   `a`'s, and nothing after the placement reads it.
//! - Each `exclude_fill(rows, why)` is a `FillGroup` of the layout's
//!   (`Declarations.fill_groups`), in the order written: the instances of
//!   its rows of cells and the devices of its passive rows, which the rows'
//!   placement keeps no fill marker's space between, as the drawing merges
//!   their fill exclusions over the gaps between them
//!   (`Expanded.fill_exclusions`).
//! - Each two rows of a capacitor, or two rows of capacitor units, that a
//!   frame's `mirror_y`, or its `half_turn` about the frame's axis, makes
//!   each other's images, as the front end judges the statement's lines
//!   (`Judged.lines`: the bands between its `first` and `last` pair off in
//!   reverse order), are a
//!   `RowImage` of the frame's (`DeclaredFrame.images`), by their places
//!   among its rows, each two once in the order of the statements and
//!   their lines, a row that a statement pairs with itself its own image,
//!   across under a `half_turn`. The rows' placement holds them to be
//!   mirror images as drawn, and the rows' pairs' check takes their
//!   capacitors as pictured. A `half_turn` with a written `about` writes
//!   none, as it turns about the midpoint of two contacts, which the text
//!   can't place on the frame's axis, about which a row of a capacitor is
//!   centred; nor does a `mirror_x`, under which every band is its own
//!   image; nor a band of another kind (decisions/routing.md, "Everything
//!   in a stick diagram is written out, ...").
//!
//! Each declaration is made by the rows' crate's own parsers and checked
//! by its own checks (rows/declarations.rs), as Python's constructors make
//! and check theirs, so that a diagram's declaration and Python's agree by
//! construction: a row's pattern by `row`, a ring by `ring`, a row of
//! resistors' sides by `resistors`, a row of a capacitor's by
//! `capacitors`, a row of capacitor units' by `capacitor_units`, a row of a
//! diode's by `diodes`, a row of cells' by `instances`. What it refuses, the
//! front end has refused already
//! in a variant that resolves, but for what no check of the front end's
//! reads: a frame's name and rows, and the frames' alignment.
//!
//! A row of taps states no width of its own tap (`width`), which a diagram
//! can't say yet (proposals/done/stick.md, "Open questions", "What today's
//! rows declare that the format doesn't").

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use buffa::MessageField;
use placement_rust_proto::ledare::rows as message;
use rows::declarations::{
    self as rows_declarations, CapacitorUnits, Capacitors, CellRow, Diodes, Instances, Item,
    Resistors, RowImage, Taps, Transistors, Wrong,
};
use rows::declarations::{Half as PinsHalf, LineUp, Meet, Pins};
use rows::messages::{
    gap_message, image_message, line_up_message, meet_message, row_message, value_message,
};
use rows::native::{Native, StatedGap};
use rows::text::Value;
use stick_frontend::variant::{
    ContactSet, Def, Edge, Half, Id, Landing, LandmarkTarget, LineExpr, MidlineSource, Side,
    StatementKind, StrapJoin, SymmetryKind, Variant,
};
use stick_frontend::{Diagnostic, Span};

/// The rows' declarations of `variant`, a diagram of `text` read from the
/// file named `file` ("mirror_bank.stk"), whose places their sources name;
/// or the diagnostics, at the diagram's places, of what the rows' crate
/// refuses of them.
pub fn declarations(
    variant: &Variant,
    file: &str,
    text: &str,
) -> Result<message::Declarations, Vec<Diagnostic>> {
    let mut expansion = Expansion {
        variant,
        file,
        text,
        diagnostics: Vec::new(),
    };
    let found = expansion.layout();
    if expansion.diagnostics.is_empty() {
        Ok(found)
    } else {
        Err(expansion.diagnostics)
    }
}

/// A frame's rows as declared: each band and its declaration.
struct Rows {
    bands: Vec<Id>,
    rows: Vec<Native>,
}

struct Expansion<'a> {
    variant: &'a Variant,
    file: &'a str,
    text: &'a str,
    diagnostics: Vec<Diagnostic>,
}

impl Expansion<'_> {
    fn fail(&mut self, range: Span, text: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, text));
    }

    /// What the rows' crate refuses of the declaration of `id`, at its
    /// place, after the code of the call that the diagram's stands for.
    fn refused(&mut self, id: Id, code: &str, wrong: Wrong) {
        let range = self.variant.thing(id).range;
        self.fail(range, format!("{code}: {wrong}"));
    }

    /// The label of `id`, "" where it has none.
    fn label(&self, id: Id) -> String {
        self.variant.thing(id).label.clone().unwrap_or_default()
    }

    /// Where `id` is defined: the file and the line where its definition
    /// starts, from 1.
    fn source(&self, id: Id) -> Option<String> {
        Some(self.line(self.variant.thing(id).range))
    }

    /// The file and the line, from 1, where `range` starts.
    fn line(&self, range: Span) -> String {
        let start = (range.start as usize).min(self.text.len());
        let line = self.text[..start].matches('\n').count() + 1;
        format!("{}:{line}", self.file)
    }

    fn layout(&mut self) -> message::Declarations {
        let variant = self.variant;
        let mut frames: Vec<Rows> = variant
            .frames
            .iter()
            .map(|&frame| self.rows(frame))
            .collect();
        for rows in &mut frames {
            self.rings(rows);
        }
        let (own, between) = self.gaps(&frames);
        let several = variant.frames.len() > 1;
        let mut declared = message::Declarations::default();
        let mut named: BTreeSet<String> = BTreeSet::new();
        for ((&frame, rows), gaps) in variant.frames.iter().zip(&frames).zip(own) {
            let name = if several {
                self.frame_name(frame, rows, &mut named)
            } else {
                String::new()
            };
            declared.frames.push(message::DeclaredFrame {
                name,
                rows: rows.rows.iter().map(row_message).collect(),
                gaps: gaps.iter().map(stated_gap).collect(),
                images: self.images(frame, rows).iter().map(image_message).collect(),
                ..Default::default()
            });
        }
        declared.meets = self.meets();
        declared.line_ups = self.line_ups();
        declared.fill_groups = self.fill_groups();
        if several {
            declared.gaps = between.iter().map(stated_gap).collect();
            match self.align(&frames) {
                FrameAlignment::Value(value) => {
                    declared.align = MessageField::some(value_message(&value));
                }
                FrameAlignment::Links(links) => {
                    declared.align_links = links;
                }
            }
        }
        declared
    }

    /// The name of frame `frame` of `rows` among several: its label, or,
    /// as a diagram labels a frame only where a statement names it, its top
    /// labelled band's label, which no other frame's name is, as a label
    /// labels one thing in a variant and a band stands in one frame. The
    /// placement and the lowering name frames apart from rows
    /// (`$frame.<name>`, `$row.<name>`), so a frame named as its band is no
    /// row's. Refused where it has neither, where `named`, the frames'
    /// names before it, holds it already, or where the rows' crate refuses
    /// it.
    fn frame_name(&mut self, frame: Id, rows: &Rows, named: &mut BTreeSet<String>) -> String {
        let variant = self.variant;
        let found = variant.thing(frame).label.clone().or_else(|| {
            rows.bands
                .iter()
                .find_map(|&band| variant.thing(band).label.clone())
        });
        let range = variant.thing(frame).range;
        let Some(name) = found else {
            self.fail(
                range,
                "this frame has no label, nor a band with one, which frames side by side are \
                 named by",
            );
            return String::new();
        };
        if !named.insert(name.clone()) {
            self.fail(
                range,
                format!("this frame is named {name:?}, as a frame before it is"),
            );
        }
        let value = Value::Str(name.clone());
        if let Err(wrong) = rows_declarations::check_frame(&value, rows.rows.len()) {
            self.refused(frame, &rows_declarations::frame_call(&value), wrong);
        }
        name
    }

    /// The declarations of frame `frame`'s bands, top to bottom.
    fn rows(&mut self, frame: Id) -> Rows {
        let variant = self.variant;
        let mut found = Rows {
            bands: Vec::new(),
            rows: Vec::new(),
        };
        let rows = &variant.frame(frame).rows;
        let bodies: BTreeSet<Id> = rows
            .iter()
            .filter_map(|&id| match &variant.thing(id).def {
                Def::Resistors(row) => Some(row.body),
                Def::Diodes(row) => Some(row.body),
                _ => None,
            })
            .collect();
        for &id in rows.iter().filter(|id| !bodies.contains(id)) {
            let row = match &variant.thing(id).def {
                Def::Row(row) => self.transistors(id, row),
                Def::Rail(rail) => self.taps(id, rail),
                Def::Resistors(row) => self.resistors(id, row),
                Def::Capacitors(row) => self.capacitors(id, row),
                Def::CapacitorUnits(row) => self.capacitor_units(id, row),
                Def::Diodes(row) => self.diodes(id, row),
                Def::Cells(row) => self.instances(id, row),
                _ => continue,
            };
            found.bands.push(id);
            found.rows.push(row);
        }
        found
    }

    /// `row(...)`: its pattern as `row` reads it, and its options.
    fn transistors(&mut self, id: Id, row: &stick_frontend::variant::Row) -> Native {
        let sd = Value::from(match row.sd {
            Side::Up => "up",
            Side::Down => "down",
        });
        let dummies = Value::Int(row.dummies);
        let butted = Value::Bool(row.butted);
        let text = &row.pattern.text;
        let pattern =
            rows_declarations::row(text, &sd, &dummies, &butted).unwrap_or_else(|wrong| {
                let code = rows_declarations::row_call(text, &sd, &dummies, &butted);
                self.refused(id, &code, wrong);
                rows_declarations::Pattern {
                    left: row.pattern.left.clone(),
                    right: row.pattern.right.clone(),
                    marks: Vec::new(),
                }
            });
        Native::Cell(CellRow::Transistors(Transistors {
            name: self.label(id),
            left: pattern.left,
            right: pattern.right,
            marks: pattern.marks,
            sd,
            dummies,
            butted,
            source: self.source(id),
        }))
    }

    /// `rail(...)`: a row of taps, its `width` the tap's `rail_width`.
    fn taps(&mut self, id: Id, rail: &stick_frontend::variant::Rail) -> Native {
        let taps = Taps {
            name: self.label(id),
            net: rail.net.clone(),
            rail_width: Value::from(rail.width),
            contact_rows: Value::Int(rail.contact_rows),
            source: self.source(id),
            ..Taps::on(&rail.net)
        };
        if let Err(wrong) = rows_declarations::check_taps(&taps) {
            self.refused(id, &rows_declarations::taps_repr(&taps), wrong);
        }
        Native::Cell(CellRow::Taps(taps))
    }

    /// That a passive row's `body`, its own tap, which the row draws, states
    /// none of a tap row's own options, which the front end refuses and
    /// which have nowhere to go; `row` what the row is.
    fn own_tap(&mut self, body: Id, row: &str) {
        if let Def::Rail(rail) = &self.variant.thing(body).def
            && (rail.contact_rows != 1 || rail.width.is_some() || rail.ring.is_some())
        {
            self.fail(
                self.variant.thing(body).range,
                format!(
                    "{row} body states none of a tap row's options, `contact_rows`, `width` and \
                     `ring`, as the row draws its own tap"
                ),
            );
        }
    }

    /// `resistors(...)`: its sides as `resistors` reads them, the units that
    /// `turned` turns a half its `flipped`, a tuple, and those that it turns
    /// a quarter its `turned`, as `Resistors` holds them.
    fn resistors(&mut self, id: Id, row: &stick_frontend::variant::Resistors) -> Native {
        // Its body is its own tap, which the row draws: a tap row's own
        // options on it, which the front end refuses, have nowhere to go.
        self.own_tap(row.body, "a row of resistors'");
        let name = Value::Str(self.label(id));
        let text = &row.pattern.text;
        let tap = Value::from(match row.tap {
            Side::Up => "up",
            Side::Down => "down",
        });
        let (left, right) =
            rows_declarations::resistors(text, None, &tap).unwrap_or_else(|wrong| {
                self.refused(
                    id,
                    &rows_declarations::resistors_call(text, &name, &tap),
                    wrong,
                );
                (row.pattern.left.clone(), row.pattern.right.clone())
            });
        // Its units' half turns are its `flipped`, and its quarter turns
        // its `turned`, as the front end checked them.
        let turns = rows_declarations::resistors_turns(&row.turned).unwrap_or_else(|wrong| {
            self.fail(
                self.variant.thing(id).range,
                format!("`resistors`' `turned` {wrong}"),
            );
            rows_declarations::ResistorTurns::default()
        });
        let found = Resistors {
            left,
            right,
            name,
            tap,
            flipped: Value::Tuple(
                turns
                    .flipped
                    .iter()
                    .map(|n| Value::from(n.as_str()))
                    .collect(),
            ),
            flipped_names: turns.flipped,
            turned: turns.turned,
            source: self.source(id),
        };
        if let Err(wrong) = rows_declarations::check_resistors(&found) {
            self.refused(id, &rows_declarations::resistors_repr(&found), wrong);
        }
        Native::Resistors(found)
    }

    /// `capacitors(...)`: its capacitor, the side of its contacts and its
    /// turn as `capacitors` reads them.
    fn capacitors(&mut self, id: Id, row: &stick_frontend::variant::Capacitors) -> Native {
        let name = Value::Str(self.label(id));
        let contacts = Value::from(row.contacts.as_str());
        let text = &row.pattern.text;
        let names = rows_declarations::capacitors(text, &contacts).unwrap_or_else(|wrong| {
            let code = rows_declarations::capacitors_call(text, &name, &contacts);
            self.refused(id, &code, wrong);
            row.pattern.left.clone()
        });
        let found = Capacitors {
            names,
            name,
            contacts,
            turned: row.turned.clone(),
            source: self.source(id),
        };
        if let Err(wrong) = rows_declarations::check_capacitors(&found) {
            self.refused(id, &rows_declarations::capacitors_repr(&found), wrong);
        }
        Native::Capacitors(found)
    }

    /// `capacitor_units(...)`: its places as `capacitor_units` reads them,
    /// its halves where it has an axis, the side that its legs leave from
    /// and its capacitors' turns, as `CapacitorUnits` holds them.
    fn capacitor_units(&mut self, id: Id, row: &stick_frontend::variant::CapacitorUnits) -> Native {
        let name = Value::Str(self.label(id));
        let legs = Value::from(match row.legs {
            Side::Up => "up",
            Side::Down => "down",
        });
        let text = &row.pattern.text;
        let (places, right) =
            rows_declarations::capacitor_units(text, &legs).unwrap_or_else(|wrong| {
                let code = rows_declarations::capacitor_units_call(text, &name, &legs);
                self.refused(id, &code, wrong);
                (row.pattern.left.clone(), row.pattern.right.clone())
            });
        let found = CapacitorUnits {
            places,
            right,
            name,
            legs,
            turned: row.turned.clone(),
            source: self.source(id),
        };
        if let Err(wrong) = rows_declarations::check_capacitor_units(&found) {
            self.refused(id, &rows_declarations::capacitor_units_repr(&found), wrong);
        }
        Native::CapacitorUnits(found)
    }

    /// `diodes(...)`: its diode as `diodes` reads it; its body is its own
    /// tap, as a row of resistors' is.
    fn diodes(&mut self, id: Id, row: &stick_frontend::variant::Diodes) -> Native {
        self.own_tap(row.body, "a row of a diode's");
        let name = Value::Str(self.label(id));
        let text = &row.pattern.text;
        let names = rows_declarations::diodes(text).unwrap_or_else(|wrong| {
            self.refused(id, &rows_declarations::diodes_call(text, &name), wrong);
            row.pattern.left.clone()
        });
        let found = Diodes {
            names,
            name,
            source: self.source(id),
        };
        if let Err(wrong) = rows_declarations::check_diodes(&found) {
            self.refused(id, &rows_declarations::diodes_repr(&found), wrong);
        }
        Native::Diodes(found)
    }

    /// `cells(...)`: its halves as `instances` reads them, the instances
    /// that it mirrors and each turn, as `Instances` holds them. A row that
    /// calls a subcell places it alone, as one instance named after its
    /// `def`, which no instance of the schematic is: the rows' placement
    /// places it as the subcell's cell, an instance of no circuit
    /// (stick_format.md, "Subcells").
    fn instances(&mut self, id: Id, row: &stick_frontend::variant::Cells) -> Native {
        let name = Value::Str(self.label(id));
        let text = &row.pattern.text;
        let (left, right) = match &row.subcell {
            Some(subcell) => (vec![subcell.clone()], None),
            None => rows_declarations::instances(text).unwrap_or_else(|wrong| {
                self.refused(id, &rows_declarations::instances_call(text, &name), wrong);
                (row.pattern.left.clone(), row.pattern.right.clone())
            }),
        };
        let found = Instances {
            left,
            right,
            name,
            mirrored: row.mirrored.clone(),
            turned: row.turned.clone(),
            source: self.source(id),
        };
        if let Err(wrong) = rows_declarations::check_instances(&found) {
            self.refused(id, &rows_declarations::instances_repr(&found), wrong);
        }
        Native::Instances(found)
    }

    /// The guard rings of `rows`, as `ring(...)` states them on their
    /// taps, the inner of two first, as Python's calls are made: a rail
    /// whose `ring` names another is the bottom of a ring, named by its top
    /// rail's label, from that rail to itself.
    fn rings(&mut self, rows: &mut Rows) {
        let variant = self.variant;
        for bottom in 0..rows.bands.len() {
            let Def::Rail(rail) = &variant.thing(rows.bands[bottom]).def else {
                continue;
            };
            let Some(top_id) = rail.ring else {
                continue;
            };
            let Some(top) = rows.bands[..bottom].iter().position(|&id| id == top_id) else {
                self.fail(
                    variant.thing(rows.bands[bottom]).range,
                    format!(
                        "its ring's top, {}, isn't a rail above it in its frame",
                        variant.name(top_id)
                    ),
                );
                continue;
            };
            let items: Vec<Item> = rows.rows[top..=bottom]
                .iter()
                .map(|row| match row {
                    Native::Cell(cell) => Item::Row(cell.clone()),
                    other => Item::Other(other.name_value()),
                })
                .collect();
            let name = Value::Str(self.label(top_id));
            match rows_declarations::ring(&items, &name) {
                Ok(around) => {
                    for k in [top, bottom] {
                        if let Native::Cell(CellRow::Taps(taps)) = &mut rows.rows[k] {
                            taps.ring = self.label(top_id);
                            taps.around = around.clone();
                        }
                    }
                }
                Err(wrong) => {
                    let code = rows_declarations::ring_call(&items, &name);
                    self.refused(rows.bands[bottom], &code, wrong);
                }
            }
        }
    }

    /// Each `meet`, in the order written, as declarations.proto's `Meet`
    /// (`Declarations.meets`): each set a `PinSet` of its row's label, its
    /// half and its net, and the meet's source, the diagram's file and the
    /// line where it starts. What the rows' placement refuses of a meet, it
    /// refuses where it places them, after that source.
    fn meets(&self) -> Vec<message::Meet> {
        self.variant
            .statements
            .iter()
            .filter_map(|statement| match &statement.kind {
                StatementKind::Meet { a, b } => Some(meet_message(&Meet {
                    a: self.pins(a),
                    b: self.pins(b),
                    source: Some(self.line(statement.range)),
                })),
                _ => None,
            })
            .collect()
    }

    /// Each `line_up`, in the order written, as declarations.proto's
    /// `LineUp` (`Declarations.line_ups`), its sets and its source as a
    /// meet's. What the rows' placement refuses of a line-up, it refuses
    /// where it places them, after that source.
    fn line_ups(&self) -> Vec<message::LineUp> {
        self.variant
            .statements
            .iter()
            .filter_map(|statement| match &statement.kind {
                StatementKind::LineUp { a, b } => Some(line_up_message(&LineUp {
                    a: self.pins(a),
                    b: self.pins(b),
                    source: Some(self.line(statement.range)),
                })),
                _ => None,
            })
            .collect()
    }

    /// The set `set` as the rows' declarations name its pins: its row's
    /// label, its half, its net, and its `only`/`without` pin filter, if any.
    fn pins(&self, set: &ContactSet) -> Pins {
        Pins {
            row: self.label(set.of.band),
            half: match set.of.half {
                None => PinsHalf::Whole,
                Some(Half::Left) => PinsHalf::Left,
                Some(Half::Right) => PinsHalf::Right,
            },
            net: set.net.clone(),
            filter: set.pins.as_ref().map(|f| f.to_rows()),
        }
    }

    /// The rows of a capacitor, of capacitor units or of resistors of frame
    /// `frame`, of `rows`, that its symmetry statements make each other's
    /// images top to bottom (`DeclaredFrame.images`): of each `mirror_y`,
    /// and of each `half_turn` without a written `about`, across, the pairs
    /// of its lines (`Judged.lines`) that are both rows of a capacitor, both
    /// rows of units, or both rows of resistors, by their places among
    /// `rows`, each two once. For a subcell (`variant.part.is_some()`), a
    /// whole-frame `mirror_y` (without `within`) also records distinct pairs
    /// of transistor rows whose devices the subcell claims as top-to-bottom
    /// pair credit (`part.top_to_bottom_devices`), so the rows engine verifies
    /// their placed geometry as images (`check_transistor_images`) and credits
    /// them in the subcell's own pairs check (`statement_transistor_images`)
    /// without altering flat layouts. The front end holds two rows of units or
    /// of resistors that a statement pairs to opposite `legs`/`tap` sides, and
    /// refuses one paired with itself or with a row of another kind
    /// (frontend/symmetry.rs, `unit_images`, `resistor_images`).
    fn images(&self, frame: Id, rows: &Rows) -> Vec<RowImage> {
        let variant = self.variant;
        let passive_at = |band: Id| {
            rows.bands.iter().position(|&b| b == band).filter(|&k| {
                matches!(
                    rows.rows[k],
                    Native::Capacitors(_) | Native::CapacitorUnits(_) | Native::Resistors(_)
                )
            })
        };
        let claimed_mos = variant
            .part
            .as_ref()
            .filter(|part| !part.top_to_bottom_devices.is_empty());
        let mos_at = |band: Id| {
            let part = claimed_mos?;
            rows.bands.iter().position(|&b| b == band).filter(|&k| {
                matches!(
                    &rows.rows[k],
                    Native::Cell(CellRow::Transistors(t))
                        if t.names()
                            .any(|d| part.top_to_bottom_devices.iter().any(|p| p == d))
                )
            })
        };
        let mut found: Vec<RowImage> = Vec::new();
        for statement in &variant.frame(frame).symmetry {
            let across = match statement.kind {
                SymmetryKind::MirrorY => false,
                SymmetryKind::HalfTurn if statement.about.is_none() => true,
                _ => continue,
            };
            for &(upper, lower) in &statement.judged.lines {
                if let (Some(a), Some(b)) = (passive_at(upper), passive_at(lower)) {
                    let image = RowImage { a, b, across };
                    if !found.contains(&image) {
                        found.push(image);
                    }
                } else if !across
                    && statement.within.is_none()
                    && upper != lower
                    && let (Some(a), Some(b)) = (mos_at(upper), mos_at(lower))
                {
                    let image = RowImage {
                        a,
                        b,
                        across: false,
                    };
                    if !found.contains(&image) {
                        found.push(image);
                    }
                }
            }
        }
        found
    }

    /// Each `exclude_fill`, in the order written, as declarations.proto's
    /// `FillGroup` (`Declarations.fill_groups`): the instances of its rows
    /// of cells in `instances`, and the names of its passive rows in `rows`,
    /// as the drawing's `Expanded.fill_exclusions` names them (written.rs).
    fn fill_groups(&mut self) -> Vec<message::FillGroup> {
        let variant = self.variant;
        let mut groups = Vec::new();
        for statement in &variant.statements {
            let StatementKind::ExcludeFill { rows } = &statement.kind else {
                continue;
            };
            let (instances, passive_rows) = fill_members(variant, rows, |message| {
                self.fail(statement.range, message);
            });
            groups.push(message::FillGroup {
                instances,
                rows: passive_rows,
                source: Some(self.line(statement.range)),
                ..Default::default()
            });
        }
        groups
    }

    /// Each frame's gaps between its rows, and the gaps between the
    /// frames, as the gap statements state them.
    fn gaps(&mut self, frames: &[Rows]) -> (Vec<Vec<Gapped>>, Vec<Gapped>) {
        let variant = self.variant;
        let mut own: Vec<Vec<Gapped>> = vec![Vec::new(); frames.len()];
        let mut between: Vec<Gapped> = Vec::new();
        // The gaps stated: a frame's, or None for those between the frames,
        // and the gap's index.
        let mut stated: BTreeSet<(Option<usize>, usize)> = BTreeSet::new();
        let body_of = |id: Id| band_of(variant, frames, id);
        for statement in &variant.statements {
            let (a, b, gap) = match statement.kind {
                StatementKind::LeastGap { a, b, length } => (a, b, StatedGap::AtLeast(length)),
                StatementKind::ExactGap { a, b, length } => (a, b, StatedGap::Nm(length)),
                _ => continue,
            };
            let frame = |id: Id| variant.frames.iter().position(|&f| f == id);
            let band = |id: Id| {
                let id = body_of(id);
                frames
                    .iter()
                    .enumerate()
                    .find_map(|(f, rows)| rows.bands.iter().position(|&b| b == id).map(|k| (f, k)))
            };
            let (of, gaps, count, at) = match ((frame(a), frame(b)), (band(a), band(b))) {
                ((Some(x), Some(y)), _) if x.abs_diff(y) == 1 => {
                    (None, &mut between, frames.len(), x.min(y))
                }
                (_, (Some((f, x)), Some((g, y)))) if f == g && x.abs_diff(y) == 1 => {
                    (Some(f), &mut own[f], frames[f].rows.len(), x.min(y))
                }
                _ => {
                    self.fail(
                        statement.range,
                        format!(
                            "{} and {} aren't neighbouring bands of a frame, nor neighbouring \
                             frames",
                            variant.name(a),
                            variant.name(b)
                        ),
                    );
                    continue;
                }
            };
            if gaps.is_empty() {
                *gaps = vec![(StatedGap::AtLeast(0), String::new()); count - 1];
            }
            if !stated.insert((of, at)) {
                self.fail(
                    statement.range,
                    format!(
                        "the gap between {} and {} is stated twice",
                        variant.name(a),
                        variant.name(b)
                    ),
                );
            }
            gaps[at] = (gap, self.line(statement.range));
        }
        (own, between)
    }

    /// The frames' alignment: `align_axes(...)` where written (alone as
    /// `Declarations.align`, or combined with `layout(align = ...)` or
    /// inter-frame rail straps as `Declarations.align_links`), else `align`
    /// where it is written, else the rows whose rails the layout's straps join
    /// across the frames, one of each frame, left to right, a row of
    /// resistors' or diode's body by the row.
    fn align(&mut self, frames: &[Rows]) -> FrameAlignment {
        let variant = self.variant;
        let axis_statements: Vec<(Span, &[Id])> = variant
            .statements
            .iter()
            .filter_map(|s| match &s.kind {
                StatementKind::AlignAxes { items } => Some((s.range, items.as_slice())),
                _ => None,
            })
            .collect();
        if !axis_statements.is_empty() {
            return self.align_axes(frames, &axis_statements);
        }
        let line_statements: Vec<(Span, &[LineExpr])> = variant
            .statements
            .iter()
            .filter_map(|s| match &s.kind {
                StatementKind::AlignLines { lines } => Some((s.range, lines.as_slice())),
                _ => None,
            })
            .collect();
        if !line_statements.is_empty() {
            return self.align_lines(frames, &line_statements);
        }
        if let Some(edge) = variant.align {
            return FrameAlignment::Value(Value::from(edge.as_str()));
        }
        let groups = self.strap_rail_groups(frames);
        let frame_of = |id: Id| frames.iter().position(|rows| rows.bands.contains(&id));
        match &groups[..] {
            [] => self.fail(
                variant.thing(variant.frames[0]).range,
                "frames side by side stand level as `align` says, or at the rails that the \
                 layout's straps join across them, one rail of each frame, and these have neither",
            ),
            [(group, range)] => {
                let mut level: Vec<Option<Id>> = vec![None; frames.len()];
                let mut one = true;
                for &id in group {
                    match frame_of(id).map(|f| &mut level[f]) {
                        Some(slot @ None) => *slot = Some(id),
                        _ => one = false,
                    }
                }
                if one && level.iter().all(Option::is_some) {
                    return FrameAlignment::Value(Value::Tuple(
                        level
                            .iter()
                            .flatten()
                            .map(|&id| Value::Str(self.label(id)))
                            .collect(),
                    ));
                }
                let names: Vec<String> = group.iter().map(|&id| variant.name(id)).collect();
                self.fail(
                    *range,
                    format!(
                        "the layout's straps join the rails of {} across the frames, which \
                         isn't one rail of each frame, as frames side by side stand level at one \
                         rail of each",
                        names.join(", ")
                    ),
                );
            }
            [_, (_, range), ..] => self.fail(
                *range,
                "this strap joins rails apart from those that a strap before it joins across the \
                 frames: frames side by side stand level at one rail of each, which the layout's \
                 straps between rails join as one group",
            ),
        }
        FrameAlignment::Value(Value::None)
    }

    /// Connected groups of rail bands joined by the layout's inter-frame
    /// straps, sorted by the span of the first strap in each group.
    fn strap_rail_groups(&self, frames: &[Rows]) -> Vec<(BTreeSet<Id>, Span)> {
        let variant = self.variant;
        let mut groups: Vec<(BTreeSet<Id>, Span)> = Vec::new();
        for strap in &variant.straps {
            let rails: BTreeSet<Id> = strap
                .joins
                .iter()
                .flat_map(|item| item.joins())
                .filter_map(|join| match join {
                    StrapJoin::Rail(Landing { rail, .. }) => Some(band_of(variant, frames, *rail)),
                    _ => None,
                })
                .collect();
            if rails.len() < 2 {
                continue;
            }
            let (meeting, apart): (Vec<_>, Vec<_>) = groups
                .into_iter()
                .partition(|(group, _)| !group.is_disjoint(&rails));
            let first = meeting.first().map_or(strap.range, |(_, range)| *range);
            let mut merged = rails;
            for (group, _) in meeting {
                merged.extend(group);
            }
            groups = apart;
            groups.push((merged, first));
        }
        groups.sort_by_key(|(_, range)| (range.start, range.end));
        groups
    }

    /// The single-row placement-time axis sources declared by frame `frame`'s
    /// whole-frame `mirror_y` statements (without `within`), and whether any
    /// statement pairs two distinct passive rows (`a != b`).
    fn frame_axis_anchors(&self, frame: Id) -> (Vec<Id>, bool) {
        self.variant.frame_axis_anchors(frame)
    }

    /// Resolve a `Frame` referenced in `align_axes(...)` to its single-row
    /// placement-time horizontal axis anchor band (`Id`), or fail at `range`
    /// naming the exact remedy.
    fn frame_axis_anchor(&mut self, frame: Id, range: Span) -> Option<Id> {
        let variant = self.variant;
        let has_whole_y = variant
            .frame(frame)
            .symmetry
            .iter()
            .any(|s| s.kind == SymmetryKind::MirrorY && s.within.is_none());
        if !has_whole_y {
            let name = variant.name(frame);
            self.fail(
                range,
                format!(
                    "frame {name} has no whole-frame `mirror_y` (without `within`) to establish \
                     its horizontal axis: add `mirror_y(...)` to frame {name}, or name a rail of \
                     it in `align_axes`"
                ),
            );
            return None;
        }
        let (single_rows, has_paired_passives) = self.frame_axis_anchors(frame);
        match single_rows.as_slice() {
            [only] => Some(*only),
            [] => {
                let name = variant.name(frame);
                if has_paired_passives {
                    self.fail(
                        range,
                        format!(
                            "frame {name}'s horizontal axis is established only by a pair of \
                             passive rows, which isn't a single-row placement anchor: add a rail \
                             on frame {name}'s axis, or wrap frame {name} in a subcell with \
                             `mirror_y`"
                        ),
                    );
                } else {
                    self.fail(
                        range,
                        format!(
                            "frame {name}'s `mirror_y` has no single-row placement-time axis \
                             source (its axis comes only from wiring or pin correspondence, which \
                             is solved during routing rather than placement): add a rail on frame \
                             {name}'s axis, name a subcell `cells` row with \
                             `mirror_y(..., axis = ...)`, or wrap frame {name} in a subcell"
                        ),
                    );
                }
                None
            }
            many => {
                let name = variant.name(frame);
                let listed: Vec<String> = many.iter().map(|&id| variant.name(id)).collect();
                self.fail(
                    range,
                    format!(
                        "frame {name}'s `mirror_y` statements give more than one single-row axis \
                         source ({}): keep one axis row in frame {name}",
                        listed.join(", ")
                    ),
                );
                None
            }
        }
    }

    /// A human-readable name for frame `index` in diagnostics: its label, else
    /// its top labelled band's label, matching how `frame_name` names frames
    /// without repeating "frame a frame" for unlabelled frames.
    fn frame_label(&self, index: usize) -> String {
        let variant = self.variant;
        let frame = variant.frames[index];
        if let Some(label) = &variant.thing(frame).label {
            return format!("`{label}`");
        }
        if let Some(label) = crate::gaps::bands(variant, frame)
            .into_iter()
            .find_map(|band| variant.thing(band).label.clone())
        {
            return format!("`{label}`");
        }
        format!("#{index}")
    }

    /// Lower one or more `align_axes(...)` statements into either a full
    /// `Value::Tuple` (when every frame is covered) or an `AlignLink` spanning
    /// tree rooted at frame `0` (combining with `layout(align = ...)` or
    /// inter-frame rail straps when only a subset of frames is covered).
    fn align_axes(&mut self, frames: &[Rows], statements: &[(Span, &[Id])]) -> FrameAlignment {
        let variant = self.variant;
        let frame_of_band = |id: Id| frames.iter().position(|rows| rows.bands.contains(&id));
        let mut groups: Vec<(BTreeMap<usize, Id>, Span)> = Vec::new();
        let mut failed = false;
        for &(range, items) in statements {
            let mut own: BTreeMap<usize, (Id, Id)> = BTreeMap::new();
            for &item in items {
                let resolved = match &variant.thing(item).def {
                    Def::Frame(_) => {
                        let f = variant.frames.iter().position(|&id| id == item);
                        let band = self.frame_axis_anchor(item, range);
                        f.zip(band)
                    }
                    Def::Rail(_) => {
                        let band = band_of(variant, frames, item);
                        frame_of_band(band).and_then(|f| {
                            let frame_id = variant.frames[f];
                            let has_whole_y = variant
                                .frame(frame_id)
                                .symmetry
                                .iter()
                                .any(|s| s.kind == SymmetryKind::MirrorY && s.within.is_none());
                            if has_whole_y {
                                let (single_rows, _) = self.frame_axis_anchors(frame_id);
                                if single_rows.as_slice() != [item] {
                                    let fix = match &variant.thing(frame_id).label {
                                        Some(label) => format!(
                                            "name frame `{label}` itself to align its horizontal \
                                             axis"
                                        ),
                                        None => format!(
                                            "label frame {} and name the frame itself to align \
                                             its horizontal axis",
                                            self.frame_label(f),
                                        ),
                                    };
                                    self.fail(
                                        range,
                                        format!(
                                            "{} is not on frame {}'s horizontal `mirror_y` axis: \
                                             a rail in `align_axes` places an unmirrored frame; \
                                             {fix}",
                                            variant.name(item),
                                            self.frame_label(f),
                                        ),
                                    );
                                    return None;
                                }
                            }
                            Some((f, band))
                        })
                    }
                    _ => None,
                };
                let Some((f, band)) = resolved else {
                    failed = true;
                    continue;
                };
                if let Some(&(_, earlier_item)) = own.get(&f) {
                    failed = true;
                    if earlier_item == item {
                        self.fail(
                            range,
                            format!("{} is named twice in this `align_axes`", variant.name(item)),
                        );
                    } else {
                        self.fail(
                            range,
                            format!(
                                "frame {} appears twice in this `align_axes`: align at most one \
                                 axis or rail of each frame",
                                self.frame_label(f),
                            ),
                        );
                    }
                } else {
                    own.insert(f, (band, item));
                }
            }
            if failed {
                continue;
            }
            let (meeting, apart): (Vec<_>, Vec<_>) = groups
                .into_iter()
                .partition(|(g, _)| own.keys().any(|f| g.contains_key(f)));
            let first_range = meeting.first().map_or(range, |(_, r)| *r);
            let mut merged = BTreeMap::new();
            for (g, _) in meeting {
                for (f, band) in g {
                    merged.insert(f, band);
                }
            }
            for (f, (band, _)) in own {
                if let Some(&earlier) = merged.get(&f)
                    && earlier != band
                {
                    failed = true;
                    self.fail(
                        range,
                        format!(
                            "this `align_axes` aligns frame {} at {}, where an earlier \
                             `align_axes` aligns it at {}: one frame can't stand level at two \
                             different rows",
                            self.frame_label(f),
                            variant.name(band),
                            variant.name(earlier),
                        ),
                    );
                } else {
                    merged.insert(f, band);
                }
            }
            groups = apart;
            groups.push((merged, first_range));
        }
        if failed {
            return FrameAlignment::Value(Value::None);
        }
        groups.sort_by_key(|(_, range)| (range.start, range.end));
        if groups.len() > 1 {
            self.fail(
                groups[1].1,
                "this `align_axes` aligns frames apart from an earlier `align_axes`: frames \
                 aligned by `align_axes` must form one connected group (or connect through a \
                 shared frame)",
            );
            return FrameAlignment::Value(Value::None);
        }
        let Some((axis_group, axis_span)) = groups.into_iter().next() else {
            return FrameAlignment::Value(Value::None);
        };
        if axis_group.len() == frames.len() {
            if variant.align.is_some() {
                self.fail(
                    axis_span,
                    "this `align_axes` already aligns every frame of the layout, so \
                     `layout(align = ...)` has no uncovered frame to align: drop `align` from \
                     `layout(...)`",
                );
                return FrameAlignment::Value(Value::None);
            }
            return FrameAlignment::Value(Value::Tuple(
                (0..frames.len())
                    .map(|f| Value::Str(self.label(axis_group[&f])))
                    .collect(),
            ));
        }
        let (&s_0, &s_0_band) = axis_group.iter().next().expect("non-empty axis_group");
        if let Some(edge) = variant.align {
            let edge_kind = match edge {
                Edge::Top => message::align_anchor::Kind::TOP,
                Edge::Bottom => message::align_anchor::Kind::BOTTOM,
                Edge::Left | Edge::Right => {
                    self.fail(
                        axis_span,
                        format!(
                            "layout `align` is {:?}, which is neither \"top\" nor \"bottom\"",
                            edge.as_str()
                        ),
                    );
                    return FrameAlignment::Value(Value::None);
                }
            };
            let mut links = Vec::with_capacity(frames.len() - 1);
            for k in 1..frames.len() {
                if let Some(&band) = axis_group.get(&k)
                    && k != s_0
                {
                    links.push(row_align_link(
                        k,
                        s_0,
                        &self.label(band),
                        &self.label(s_0_band),
                    ));
                } else {
                    links.push(edge_align_link(k, 0, edge_kind));
                }
            }
            return FrameAlignment::Links(links);
        }
        // Partial `align_axes` without `layout(align = ...)`: combine with
        // inter-frame rail straps into one spanning tree rooted at frame 0.
        let mut edges: Vec<(usize, usize, Id, Id, Span)> = Vec::new();
        for (&f, &band) in axis_group.iter().skip(1) {
            edges.push((s_0, f, s_0_band, band, axis_span));
        }
        for (group, range) in self.strap_rail_groups(frames) {
            let mut by_frame: BTreeMap<usize, Id> = BTreeMap::new();
            let mut one = true;
            for &id in &group {
                match frame_of_band(id) {
                    Some(f) if !by_frame.contains_key(&f) => {
                        by_frame.insert(f, id);
                    }
                    _ => one = false,
                }
            }
            if !one {
                let names: Vec<String> = group.iter().map(|&id| variant.name(id)).collect();
                self.fail(
                    range,
                    format!(
                        "the layout's straps join the rails of {} across the frames, which \
                         isn't one rail of each frame, as frames side by side stand level at one \
                         rail of each",
                        names.join(", ")
                    ),
                );
                return FrameAlignment::Value(Value::None);
            }
            if let Some((&g_0, &gb_0)) = by_frame.iter().next() {
                for (&f, &gb) in by_frame.iter().skip(1) {
                    edges.push((g_0, f, gb_0, gb, range));
                }
            }
        }
        let n = frames.len();
        let mut uf: Vec<usize> = (0..n).collect();
        let find = |uf: &mut [usize], mut x: usize| -> usize {
            while uf[x] != x {
                uf[x] = uf[uf[x]];
                x = uf[x];
            }
            x
        };
        let mut row_uf: BTreeMap<Id, Id> = BTreeMap::new();
        let find_row = |row_uf: &mut BTreeMap<Id, Id>, mut x: Id| -> Id {
            while let Some(&p) = row_uf.get(&x) {
                if p == x {
                    break;
                }
                x = p;
            }
            x
        };
        let mut adj: Vec<Vec<(usize, Id, Id)>> = vec![Vec::new(); n];
        for (u, v, bu, bv, range) in edges {
            let ru = find(&mut uf, u);
            let rv = find(&mut uf, v);
            if ru == rv {
                if find_row(&mut row_uf, bu) == find_row(&mut row_uf, bv) {
                    continue;
                }
                self.fail(
                    range,
                    format!(
                        "frames {} and {} are aligned both by `align_axes` and by rail straps on \
                         different rows, which overconstrains their vertical alignment: remove \
                         one or set `layout(align = ...)`",
                        self.frame_label(u),
                        self.frame_label(v),
                    ),
                );
                return FrameAlignment::Value(Value::None);
            }
            uf[rv] = ru;
            let rbu = find_row(&mut row_uf, bu);
            let rbv = find_row(&mut row_uf, bv);
            row_uf.insert(rbv, rbu);
            adj[u].push((v, bu, bv));
            adj[v].push((u, bv, bu));
        }
        let root_axis = find(&mut uf, s_0);
        let unreached: Vec<String> = (0..n)
            .filter(|&f| find(&mut uf, f) != root_axis)
            .map(|f| self.frame_label(f))
            .collect();
        if !unreached.is_empty() {
            let noun = if unreached.len() == 1 {
                "frame"
            } else {
                "frames"
            };
            let verb = if unreached.len() == 1 { "is" } else { "are" };
            self.fail(
                axis_span,
                format!(
                    "{noun} {} {verb} aligned by neither `align_axes` nor an inter-frame rail \
                     strap: add them to `align_axes(...)`, strap a rail across, or set \
                     `layout(align = \"top\" | \"bottom\")`",
                    unreached.join(", "),
                ),
            );
            return FrameAlignment::Value(Value::None);
        }
        // Orient the spanning tree from frame 0 in topological BFS order.
        let mut visited = vec![false; n];
        let mut queue = VecDeque::from([0usize]);
        visited[0] = true;
        let mut links = Vec::with_capacity(n - 1);
        while let Some(parent) = queue.pop_front() {
            for &(child, parent_band, child_band) in &adj[parent] {
                if visited[child] {
                    continue;
                }
                visited[child] = true;
                links.push(row_align_link(
                    child,
                    parent,
                    &self.label(child_band),
                    &self.label(parent_band),
                ));
                queue.push_back(child);
            }
        }
        FrameAlignment::Links(links)
    }

    /// Resolve a `LineExpr` inside `align_lines(...)` into `(frame_index, AlignAnchor)`
    /// fixed from a single row during placement, resolving local landmarks first.
    /// Unlike legacy `align_axes`, off-axis rails in mirrored frames are allowed
    /// because aligning translates the entire frame while preserving symmetry
    /// about the frame's own axis.
    fn resolve_align_line(
        &mut self,
        frames: &[Rows],
        expr: &LineExpr,
    ) -> Option<(usize, message::AlignAnchor)> {
        let variant = self.variant;
        let frame_of_band = |id: Id| frames.iter().position(|rows| rows.bands.contains(&id));
        let find_instance_row = |inst: &str| -> Option<(usize, Id)> {
            for (f, rows) in frames.iter().enumerate() {
                for &band in &rows.bands {
                    if let Def::Cells(cells) = &variant.thing(band).def
                        && cells.subcell.is_none()
                        && cells.pattern.half(None).iter().any(|n| n.as_str() == inst)
                    {
                        return Some((f, band));
                    }
                }
            }
            None
        };
        let mut cur = expr;
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        while let LineExpr::Landmark { name, range } = cur {
            if !seen.insert(name.as_str()) {
                self.fail(*range, format!("cyclic landmark {name:?} in `align_lines`"));
                return None;
            }
            let Some(next) = variant
                .interface
                .as_ref()
                .and_then(|iface| iface.landmarks.iter().find(|l| l.name == *name))
            else {
                self.fail(
                    *range,
                    format!("unknown landmark {name:?} in `align_lines`"),
                );
                return None;
            };
            cur = &next.line;
        }
        match cur {
            LineExpr::Axis { mirror, range } => {
                let (frame_idx, sym) = variant.mirror_of(*mirror);
                if sym.kind != SymmetryKind::MirrorY || sym.within.is_some() {
                    self.fail(
                        *range,
                        format!(
                            "`align_lines` requires a horizontal whole-frame `mirror_y` axis, not {}",
                            variant.name(*mirror)
                        ),
                    );
                    return None;
                }
                let band = self.frame_axis_anchor(variant.frames[frame_idx], *range)?;
                Some((
                    frame_idx,
                    message::AlignAnchor {
                        kind: message::align_anchor::Kind::ROW.into(),
                        row: self.label(band),
                        ..Default::default()
                    },
                ))
            }
            LineExpr::LandmarkOf {
                target,
                name,
                range,
            } => match target {
                LandmarkTarget::Instance(inst, _) => {
                    let Some((f, band)) = find_instance_row(inst) else {
                        if let Some((sub_row, sub)) =
                            variant.things.iter().enumerate().find_map(|(i, thing)| {
                                match &thing.def {
                                    Def::Cells(c) => {
                                        let sub = c.subcell.as_deref()?;
                                        variant
                                            .callees
                                            .iter()
                                            .any(|p| {
                                                p.name == sub
                                                    && p.instances.iter().any(|x| x == inst)
                                            })
                                            .then_some((Id(i as u32), sub))
                                    }
                                    _ => None,
                                }
                            })
                        {
                            let row_name = variant.name(sub_row);
                            self.fail(
                                *range,
                                format!(
                                    "`landmark_of({inst:?}, {name:?})` in `align_lines` cannot \
                                     reach through private subcell `{sub}` placed in {row_name} \
                                     to inner instance {inst:?}: use `landmark_of({row_name}, \
                                     \"<landmark>\")`"
                                ),
                            );
                        } else {
                            self.fail(
                                *range,
                                format!(
                                    "`landmark_of({inst:?}, {name:?})` in `align_lines`: instance \
                                     {inst:?} is not placed in any active row of cells"
                                ),
                            );
                        }
                        return None;
                    };
                    Some((
                        f,
                        message::AlignAnchor {
                            kind: message::align_anchor::Kind::LANDMARK.into(),
                            row: self.label(band),
                            instance: inst.clone(),
                            landmark: name.clone(),
                            ..Default::default()
                        },
                    ))
                }
                LandmarkTarget::Row(row_id, _) => {
                    let Some(f) = frame_of_band(*row_id) else {
                        self.fail(
                            *range,
                            format!(
                                "`landmark_of` row {} in `align_lines` is not placed in any frame",
                                variant.name(*row_id)
                            ),
                        );
                        return None;
                    };
                    let Def::Cells(cells) = &variant.thing(*row_id).def else {
                        self.fail(
                            *range,
                            format!(
                                "`landmark_of` row {} in `align_lines` is not a row of cells",
                                variant.name(*row_id)
                            ),
                        );
                        return None;
                    };
                    let instance = if let Some(subcell) = &cells.subcell {
                        subcell.clone()
                    } else {
                        let placed = cells.pattern.half(None);
                        match placed.as_slice() {
                            [only] => (*only).to_string(),
                            [] => {
                                self.fail(
                                    *range,
                                    format!(
                                        "`landmark_of` row {} in `align_lines` places no instance",
                                        variant.name(*row_id)
                                    ),
                                );
                                return None;
                            }
                            _ => {
                                self.fail(
                                    *range,
                                    format!(
                                        "`landmark_of` row {} in `align_lines` places multiple \
                                         instances ({}): pass the specific instance name string to \
                                         `landmark_of`",
                                        variant.name(*row_id),
                                        placed
                                            .iter()
                                            .map(|s| s.as_str())
                                            .collect::<Vec<_>>()
                                            .join(", "),
                                    ),
                                );
                                return None;
                            }
                        }
                    };
                    Some((
                        f,
                        message::AlignAnchor {
                            kind: message::align_anchor::Kind::LANDMARK.into(),
                            row: self.label(*row_id),
                            instance,
                            landmark: name.clone(),
                            ..Default::default()
                        },
                    ))
                }
            },
            LineExpr::Midline {
                first,
                second,
                range,
            } => {
                let resolve_src = |this: &mut Self,
                                   src: &MidlineSource|
                 -> Option<(usize, message::AlignAnchor)> {
                    match src {
                        MidlineSource::Conductor(id, src_range) => match &variant.thing(*id).def {
                            Def::Rail(_) => {
                                let band = band_of(variant, frames, *id);
                                let f = frame_of_band(band)?;
                                Some((
                                    f,
                                    message::AlignAnchor {
                                        kind: message::align_anchor::Kind::ROW.into(),
                                        row: this.label(band),
                                        ..Default::default()
                                    },
                                ))
                            }
                            Def::Column(_) => {
                                this.fail(
                                    *src_range,
                                    format!(
                                        "`align_lines` aligns horizontal lines vertically, \
                                                 not vertical column {}",
                                        variant.name(*id)
                                    ),
                                );
                                None
                            }
                            _ => {
                                this.fail(
                                    *src_range,
                                    format!(
                                        "`align_lines` requires a line fixed during row \
                                                 placement, not {} which is routed after placement",
                                        variant.name(*id)
                                    ),
                                );
                                None
                            }
                        },
                        MidlineSource::Site {
                            pin,
                            range: src_range,
                        } => {
                            let Some((f, band)) = find_instance_row(&pin.device) else {
                                if let Some((sub_row, sub)) =
                                    variant.things.iter().enumerate().find_map(|(i, thing)| {
                                        match &thing.def {
                                            Def::Cells(c) => {
                                                let sub = c.subcell.as_deref()?;
                                                variant
                                                    .callees
                                                    .iter()
                                                    .any(|p| {
                                                        p.name == sub
                                                            && p.instances
                                                                .iter()
                                                                .any(|x| x == &pin.device)
                                                    })
                                                    .then_some((Id(i as u32), sub))
                                            }
                                            _ => None,
                                        }
                                    })
                                {
                                    let row_name = variant.name(sub_row);
                                    this.fail(
                                        *src_range,
                                        format!(
                                            "`midline({})` in `align_lines` cannot reach through \
                                             private subcell `{sub}` placed in {row_name} to inner \
                                             instance {:?}: use `landmark_of({row_name}, ...)` or \
                                             `contact_set({row_name}, ...)`",
                                            pin.code(),
                                            pin.device
                                        ),
                                    );
                                } else {
                                    this.fail(
                                        *src_range,
                                        format!(
                                            "`midline({})` in `align_lines`: instance {:?} is not \
                                             placed in any active row of cells",
                                            pin.code(),
                                            pin.device
                                        ),
                                    );
                                }
                                return None;
                            };
                            Some((
                                f,
                                message::AlignAnchor {
                                    kind: message::align_anchor::Kind::SITE.into(),
                                    row: this.label(band),
                                    instance: pin.device.clone(),
                                    port: pin.terminal.clone(),
                                    site: pin
                                        .site
                                        .as_ref()
                                        .map(|s| s.value.clone())
                                        .unwrap_or_default(),
                                    ..Default::default()
                                },
                            ))
                        }
                        MidlineSource::ContactSet(set) => {
                            if let Def::Cells(c) = &variant.thing(set.of.band).def
                                && let Some(sub) = &c.subcell
                                && set.of.half.is_none()
                                && let Some(f) = frame_of_band(set.of.band)
                            {
                                let site = match set.pins.as_ref() {
                                    None => Some(String::new()),
                                    Some(filter)
                                        if filter.kind
                                            == stick_frontend::variant::PinFilterKind::OnlySites
                                            && filter.sites.len() == 1 =>
                                    {
                                        Some(filter.sites[0].value.clone())
                                    }
                                    _ => None,
                                };
                                if let Some(site) = site {
                                    return Some((
                                        f,
                                        message::AlignAnchor {
                                            kind: message::align_anchor::Kind::SITE.into(),
                                            row: this.label(set.of.band),
                                            instance: sub.clone(),
                                            port: set.net.clone(),
                                            site,
                                            ..Default::default()
                                        },
                                    ));
                                }
                            }
                            this.fail(
                                set.range,
                                "`align_lines` does not accept `contact_set(...)` in \
                                     `midline`: use `landmark_of(...)`, `site(...)`, or a \
                                     single-site private subcell `contact_set(row, net, \
                                     only_sites = [\"<key>\"])`",
                            );
                            None
                        }
                    }
                };
                let (fa, aa) = resolve_src(self, first)?;
                let Some(second) = second else {
                    return Some((fa, aa));
                };
                let (fb, ab) = resolve_src(self, second)?;
                if fa != fb {
                    self.fail(
                        *range,
                        "`align_lines` cannot align a `midline` spanning two different frames",
                    );
                    return None;
                }
                if aa == ab {
                    return Some((fa, aa));
                }
                fn anchor_key(a: &message::AlignAnchor) -> (i32, &str, &str, &str, &str, &str) {
                    (
                        a.kind.to_i32(),
                        a.row.as_str(),
                        a.instance.as_str(),
                        a.port.as_str(),
                        a.site.as_str(),
                        a.landmark.as_str(),
                    )
                }
                let (first_anchor, second_anchor) = if anchor_key(&aa) <= anchor_key(&ab) {
                    (aa, ab)
                } else {
                    (ab, aa)
                };
                let row = first_anchor.row.clone();
                Some((
                    fa,
                    message::AlignAnchor {
                        kind: message::align_anchor::Kind::MIDLINE_PAIR.into(),
                        row,
                        first: MessageField::some(first_anchor),
                        second: MessageField::some(second_anchor),
                        ..Default::default()
                    },
                ))
            }
            LineExpr::Landmark { .. } => None,
        }
    }

    /// Lower `align_lines(...)` statements into `Declarations.align_links`
    /// forming a spanning tree rooted at frame 0 (combining with
    /// `layout(align = ...)` or inter-frame rail straps when only a subset of
    /// frames is covered).
    fn align_lines(
        &mut self,
        frames: &[Rows],
        statements: &[(Span, &[LineExpr])],
    ) -> FrameAlignment {
        let variant = self.variant;
        let frame_of_band = |id: Id| frames.iter().position(|rows| rows.bands.contains(&id));
        let mut groups: Vec<(BTreeMap<usize, message::AlignAnchor>, Span)> = Vec::new();
        let mut failed = false;
        for &(range, lines) in statements {
            let mut own: BTreeMap<usize, message::AlignAnchor> = BTreeMap::new();
            for line in lines {
                let Some((f, anchor)) = self.resolve_align_line(frames, line) else {
                    failed = true;
                    continue;
                };
                if let std::collections::btree_map::Entry::Vacant(e) = own.entry(f) {
                    e.insert(anchor);
                } else {
                    failed = true;
                    self.fail(
                        line.range(),
                        format!(
                            "frame {} appears twice in this `align_lines`: align at most one \
                             horizontal line per frame",
                            self.frame_label(f),
                        ),
                    );
                }
            }
            if failed {
                continue;
            }
            let (meeting, apart): (Vec<_>, Vec<_>) = groups
                .into_iter()
                .partition(|(g, _)| own.keys().any(|f| g.contains_key(f)));
            let first_range = meeting.first().map_or(range, |(_, r)| *r);
            let mut merged = BTreeMap::new();
            for (g, _) in meeting {
                for (f, anchor) in g {
                    merged.insert(f, anchor);
                }
            }
            for (f, anchor) in own {
                if let Some(earlier) = merged.get(&f)
                    && *earlier != anchor
                {
                    failed = true;
                    self.fail(
                        range,
                        format!(
                            "this `align_lines` aligns frame {} on a different line than an \
                             earlier `align_lines`: one frame cannot be aligned at two different \
                             lines",
                            self.frame_label(f),
                        ),
                    );
                } else {
                    merged.insert(f, anchor);
                }
            }
            groups = apart;
            groups.push((merged, first_range));
        }
        if failed {
            return FrameAlignment::Value(Value::None);
        }
        groups.sort_by_key(|(_, range)| (range.start, range.end));
        if groups.len() > 1 {
            self.fail(
                groups[1].1,
                "these `align_lines` statements align separate groups of frames: connect them \
                 through a shared frame or combine them into one group",
            );
            return FrameAlignment::Value(Value::None);
        }
        let Some((line_group, line_span)) = groups.into_iter().next() else {
            return FrameAlignment::Value(Value::None);
        };
        let n = frames.len();
        if line_group.len() == n {
            if variant.align.is_some() {
                self.fail(
                    line_span,
                    "this `align_lines` already aligns every frame, so `layout(align = ...)` \
                     conflicts with it: drop `align` from `layout(...)`",
                );
                return FrameAlignment::Value(Value::None);
            }
            let ref_anchor = line_group[&0].clone();
            let links = (1..n)
                .map(|f| anchor_align_link(f, 0, line_group[&f].clone(), ref_anchor.clone()))
                .collect();
            return FrameAlignment::Links(links);
        }
        let (&s_0, s_0_anchor) = line_group.iter().next().expect("non-empty line_group");
        if let Some(edge) = variant.align {
            let edge_kind = match edge {
                Edge::Top => message::align_anchor::Kind::TOP,
                Edge::Bottom => message::align_anchor::Kind::BOTTOM,
                Edge::Left | Edge::Right => {
                    self.fail(
                        line_span,
                        format!(
                            "layout `align` is {:?}, which is neither \"top\" nor \"bottom\"",
                            edge.as_str()
                        ),
                    );
                    return FrameAlignment::Value(Value::None);
                }
            };
            let mut links = Vec::with_capacity(n - 1);
            for k in 1..n {
                if let Some(anchor) = line_group.get(&k)
                    && k != s_0
                {
                    links.push(anchor_align_link(
                        k,
                        s_0,
                        anchor.clone(),
                        s_0_anchor.clone(),
                    ));
                } else {
                    links.push(edge_align_link(k, 0, edge_kind));
                }
            }
            return FrameAlignment::Links(links);
        }
        // Combine partial `align_lines` with inter-frame rail straps into one spanning tree.
        let mut edges: Vec<(
            usize,
            usize,
            message::AlignAnchor,
            message::AlignAnchor,
            Span,
        )> = Vec::new();
        for (&f, anchor) in line_group.iter().skip(1) {
            edges.push((s_0, f, s_0_anchor.clone(), anchor.clone(), line_span));
        }
        for (group, range) in self.strap_rail_groups(frames) {
            let mut by_frame: BTreeMap<usize, Id> = BTreeMap::new();
            let mut one = true;
            for &id in &group {
                match frame_of_band(id) {
                    Some(f) if !by_frame.contains_key(&f) => {
                        by_frame.insert(f, id);
                    }
                    _ => one = false,
                }
            }
            if !one {
                let names: Vec<String> = group.iter().map(|&id| variant.name(id)).collect();
                self.fail(
                    range,
                    format!(
                        "the layout's straps join the rails of {} across the frames, which isn't \
                         one rail of each frame",
                        names.join(", ")
                    ),
                );
                return FrameAlignment::Value(Value::None);
            }
            if let Some((&g_0, &gb_0)) = by_frame.iter().next() {
                let a0 = message::AlignAnchor {
                    kind: message::align_anchor::Kind::ROW.into(),
                    row: self.label(gb_0),
                    ..Default::default()
                };
                for (&f, &gb) in by_frame.iter().skip(1) {
                    let af = message::AlignAnchor {
                        kind: message::align_anchor::Kind::ROW.into(),
                        row: self.label(gb),
                        ..Default::default()
                    };
                    edges.push((g_0, f, a0.clone(), af, range));
                }
            }
        }
        let mut uf: Vec<usize> = (0..n).collect();
        let find = |uf: &mut [usize], mut x: usize| -> usize {
            while uf[x] != x {
                uf[x] = uf[uf[x]];
                x = uf[x];
            }
            x
        };
        let mut adj: Vec<Vec<(usize, message::AlignAnchor, message::AlignAnchor)>> =
            vec![Vec::new(); n];
        for (u, v, au, av, range) in edges {
            let ru = find(&mut uf, u);
            let rv = find(&mut uf, v);
            if ru == rv {
                self.fail(
                    range,
                    format!(
                        "frames {} and {} are overconstrained by `align_lines` and inter-frame \
                         rail straps: remove one or set `layout(align = ...)`",
                        self.frame_label(u),
                        self.frame_label(v),
                    ),
                );
                return FrameAlignment::Value(Value::None);
            }
            uf[rv] = ru;
            adj[u].push((v, au.clone(), av.clone()));
            adj[v].push((u, av, au));
        }
        let root_line = find(&mut uf, s_0);
        let unreached: Vec<String> = (0..n)
            .filter(|&f| find(&mut uf, f) != root_line)
            .map(|f| self.frame_label(f))
            .collect();
        if !unreached.is_empty() {
            self.fail(
                line_span,
                format!(
                    "frame(s) {} not connected to `align_lines` or inter-frame rail straps: add \
                     them to `align_lines(...)` or set `layout(align = \"top\" | \"bottom\")`",
                    unreached.join(", "),
                ),
            );
            return FrameAlignment::Value(Value::None);
        }
        let mut visited = vec![false; n];
        let mut queue = VecDeque::from([0usize]);
        visited[0] = true;
        let mut links = Vec::with_capacity(n - 1);
        while let Some(parent) = queue.pop_front() {
            for (child, parent_anchor, child_anchor) in &adj[parent] {
                if visited[*child] {
                    continue;
                }
                visited[*child] = true;
                links.push(anchor_align_link(
                    *child,
                    parent,
                    child_anchor.clone(),
                    parent_anchor.clone(),
                ));
                queue.push_back(*child);
            }
        }
        FrameAlignment::Links(links)
    }
}

fn anchor_align_link(
    frame: usize,
    reference: usize,
    anchor: message::AlignAnchor,
    ref_anchor: message::AlignAnchor,
) -> message::AlignLink {
    message::AlignLink {
        frame: i32::try_from(frame).expect("frames within 32 bits"),
        reference: i32::try_from(reference).expect("frames within 32 bits"),
        anchor: MessageField::some(anchor),
        ref_anchor: MessageField::some(ref_anchor),
        ..Default::default()
    }
}

/// What `Expansion::align` emits for multi-frame layouts: either `Declarations.align`
/// or `Declarations.align_links`.
enum FrameAlignment {
    Value(Value),
    Links(Vec<message::AlignLink>),
}

fn edge_align_link(
    frame: usize,
    reference: usize,
    kind: message::align_anchor::Kind,
) -> message::AlignLink {
    let anchor = || {
        MessageField::some(message::AlignAnchor {
            kind: kind.into(),
            row: String::new(),
            ..Default::default()
        })
    };
    message::AlignLink {
        frame: i32::try_from(frame).expect("frames within 32 bits"),
        reference: i32::try_from(reference).expect("frames within 32 bits"),
        anchor: anchor(),
        ref_anchor: anchor(),
        ..Default::default()
    }
}

fn row_align_link(frame: usize, reference: usize, row: &str, ref_row: &str) -> message::AlignLink {
    let anchor = |name: &str| {
        MessageField::some(message::AlignAnchor {
            kind: message::align_anchor::Kind::ROW.into(),
            row: name.to_string(),
            ..Default::default()
        })
    };
    message::AlignLink {
        frame: i32::try_from(frame).expect("frames within 32 bits"),
        reference: i32::try_from(reference).expect("frames within 32 bits"),
        anchor: anchor(row),
        ref_anchor: anchor(ref_row),
        ..Default::default()
    }
}

/// The block members and passive rows of `rows`, an `exclude_fill`
/// statement's rows, in the order written, each once: a row of cells'
/// instances in `members`, and a passive row's label (a row of resistors', of
/// a capacitor's or of capacitor units') in `passive_rows`. A row of cells that places a subcell
/// has an empty pattern and contributes nothing, keeping existing diagrams'
/// behaviour unchanged. Calls `fail` if a row of a kind the statement does
/// not take reaches the expansion.
pub(crate) fn fill_members(
    variant: &Variant,
    rows: &[Id],
    mut fail: impl FnMut(String),
) -> (Vec<String>, Vec<String>) {
    let mut members = Vec::new();
    let mut passive_rows = Vec::new();
    let push = |target: &mut Vec<String>, name: &String| {
        if !target.contains(name) {
            target.push(name.clone());
        }
    };
    for &row in rows {
        let thing = variant.thing(row);
        match &thing.def {
            Def::Cells(cells) => cells
                .pattern
                .devices()
                .for_each(|name| push(&mut members, name)),
            Def::Resistors(_) | Def::Capacitors(_) | Def::CapacitorUnits(_) => {
                let label = thing.label.clone().unwrap_or_default();
                push(&mut passive_rows, &label);
            }
            Def::Frame(_)
            | Def::Column(_)
            | Def::Row(_)
            | Def::Diodes(_)
            | Def::Rail(_)
            | Def::Track(_)
            | Def::Wire(_)
            | Def::Via(_)
            | Def::Strap(_)
            | Def::Mirror(_) => fail(format!(
                "`exclude_fill` names {}, a `{}`: the statement takes rows of cells, resistors, \
                 capacitors or capacitor units alone, a fault of Ledare's",
                variant.name(row),
                thing.def.word(),
            )),
        }
    }
    (members, passive_rows)
}

/// The band that `id` stands for among `frames`' bands: a row of resistors
/// or of a diode for its body, which is no row of its own, else itself.
fn band_of(variant: &Variant, frames: &[Rows], id: Id) -> Id {
    frames
        .iter()
        .flat_map(|rows| &rows.bands)
        .copied()
        .find(|&band| match &variant.thing(band).def {
            Def::Resistors(row) => row.body == id,
            Def::Diodes(row) => row.body == id,
            _ => false,
        })
        .unwrap_or(id)
}

/// A gap as the declarations state it, with where it is stated: the file
/// and the line of its statement, as a row's source names where it is
/// declared, "" for a gap that no statement states (`StatedGap.source`).
type Gapped = (StatedGap, String);

/// `gapped` as its message, with its statement's place.
fn stated_gap((gap, source): &Gapped) -> message::StatedGap {
    message::StatedGap {
        source: source.clone(),
        ..gap_message(gap)
    }
}

#[cfg(test)]
#[path = "declarations_tests.rs"]
mod tests;
