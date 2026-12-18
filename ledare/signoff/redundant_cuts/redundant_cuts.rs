// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The redundant cuts' check of a finished cell: each connection by one cut, in
//! the sign-off report's findings, but on the nets that the block states keep
//! single cuts, shortfalls that it accepts, which the report lists apart
//! (docs/internal/decisions/signoff.md, "The redundant cuts hold every connection
//! to two cuts ..."). The sign-off program runs it on a cell's shapes
//! (signoff/cells, `Cells::redundant_cuts`); its tests of cells read this
//! package's fixtures (redundant_cuts_fixtures_test.rs;
//! proposals/done/layout_in_rust.md, step 15j).
//!
//! SKY130 x.18 recommends adding a second cut wherever there is room, from
//! mcon through via4. Its exceptions for areaid.core and areaid.standarc
//! do not apply to Ledare's layouts. GF180MCU §7.12 note 2 and §7.14 note 3
//! recommend redundancy for contacts and vias without giving a count.
//! Ledare's check requires two cuts per connection, as decided 2026-10-31, so the
//! check reads the cell flat, its children's shapes with its own, for each cut
//! that the PDK's answer names (`RedundantCutRules.cuts`):
//!
//! - a connection is a piece of the cut's conductor below and one of its
//!   conductor above, each the shapes of the layer and of one net that touch,
//!   with the cuts of the layer between the two (`cut_connections.connections`,
//!   by which the lowering finds the vias that make one alone); one by a single
//!   cut breaks the rule, whether or not a second would fit;
//! - a single cut on a net that the cell that holds it states keeps single cuts
//!   (`Layout.single_cuts`, `Cell.single_cuts`) is the block's stated
//!   technique. Its `guideline_declines` entry pins the item and count; the
//!   report lists the statement's reason, as the sign-off table names it. Of a
//!   statement that names the routing's vias that keep one cut (`at`), only a
//!   cut that one of those vias drew, as the cell records them
//!   (`Cell.named_cuts`), which the report lists with its via's name, and any
//!   other single cut on its nets breaks the rule;
//! - a single cut that the rows drew alone on its layer of a stack whose count
//!   the size of what it contacts sets, a source's, a drain's, a butted tap's,
//!   a tap row's or a resistor's head's, as the cell records them
//!   (`Cell.sized_cuts`), is accepted by that size, with a reason that names
//!   what holds it and how to make room for a second ("MD3's source holds one
//!   mcon at its width: widen it for a second"), which its entry pins as a
//!   statement's; a statement whose nets cover it gives its reason instead;
//! - a finding names the routing's vias that drew its single cuts, as the cell
//!   records each cut that a via drew alone (`Cell.named_cuts`), each by its
//!   name in the drawing that drew it and that drawing apart, a placed
//!   block's path and a subcell's (`Via`), by which a block states them, and
//!   gives those that no via drew by their drawing and their net there
//!   (`Unnamed`), each with the cell that its drawing is of, the source
//!   layout of every placement of it;
//! - what the findings ask of the layouts' statements is decided once for
//!   them all, of each source layout, net and mirror image, as edits that
//!   each finding gives its own of (advice.rs, `advise`);
//! - an item is the cut's net and its layer, "vdd: mcon", the net as the cell
//!   names it, a placed block's port by its parent's net (`cell.Nets`), as the
//!   contact coverage names its items, at the item's first such connection from
//!   the bottom left, with how many it has; a finding has no value, as every
//!   one breaks the rule.
//!
//! The descriptor's answer says what it holds: the cuts (`limits`); a hazard
//! that a deck answers is DRC's, and one that is unchecked the report lists
//! without a finding.
//!
//! The caller, the sign-off program's cells (`signoff_cells::Cells`,
//! signoff/cells/cells.rs), gives each held cut layer's cuts and the conductors
//! below and above it (`Layer`), each net as the cells' tree's `Nets` name it,
//! and what the cells state of single cuts (`Statements`), which it reads of
//! the cells' records, all of the cells' message. The connections are the crate
//! `cut_connections`'.
//!
//! Names are UTF-8 strings, compared and ordered by Unicode scalar value. A
//! finding and a stated shortfall come back as their fields, of which the
//! caller makes the report's.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use geometry::Rect;

#[path = "advice.rs"]
mod advice;

pub use advice::{Alone, Conflict, Edit, EntryEdit, Recorded, Source, Whole, advise};

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "redundant_cuts";

/// A cut of a held layer: the path of the cell that holds it, that cell's
/// name, the scope of the drawing that drew it, its rectangle where it is
/// in the top cell, its net as its cell names it, as the top cell does, its
/// walk serial, and its direct (level-1) holder instance index if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    pub path: String,
    pub cell: String,
    pub scope: String,
    pub rect: Rect,
    pub net: String,
    pub named: String,
    pub serial: u64,
    pub holder: Option<usize>,
}

/// A held cut layer as the check reads it: its name, the layers it joins,
/// below in their order and above, its cuts, and the conductors of each
/// layer below and of the layer above, each with its net as the top cell
/// names it, "" for none, plus optional parallel direct holder indices for
/// those conductors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub below: Vec<String>,
    pub above: String,
    pub cuts: Vec<Cut>,
    pub lows: Vec<(String, Vec<(Rect, String)>)>,
    pub highs: Vec<(Rect, String)>,
    pub low_holders: Vec<(String, Vec<Option<usize>>)>,
    pub high_holders: Vec<Option<usize>>,
}

/// What the cells state of single cuts: by each drawing's cell's path and
/// its scope, the nets that it states keep them at every connection, each
/// with its reason; the cuts that the vias that its statements name drew,
/// each by its path, its scope, its layer and its rectangle where it is in
/// the top cell, with the via's name and the reason; the cuts that its rows
/// drew alone by their size, by the same key, each with what holds it, its
/// device and its terminal (`Sized`); the cuts that its routing's vias
/// drew, by the same key, each with its via and its drawing (`Via`); and
/// by its name, each cell's source layout, what the advice reads of it
/// (`Source`).
/// Placement-serial provenance parallel to legacy path-keyed `Statements` so
/// per-part child attribution never confuses two visits sharing a flattened
/// path string (such as direct `"a/b"` vs nested `"a"` -> `"b"`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatementOrigins {
    pub tracked: bool,
    pub stated_serial: HashMap<(String, String), HashMap<String, u64>>,
    pub named_serial: HashMap<(String, String, String, Rect), u64>,
    pub sized_serial: HashMap<(String, String, String, Rect), u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Statements {
    pub stated: HashMap<(String, String), HashMap<String, String>>,
    pub named: HashMap<(String, String, String, Rect), (String, String)>,
    pub sized: HashMap<(String, String, String, Rect), Sized>,
    pub vias: HashMap<(String, String, String, Rect), Via>,
    pub sources: BTreeMap<String, Source>,
    pub origins: StatementOrigins,
}

/// A routing via that drew a cut: its name in the drawing that drew it, as
/// that drawing's choices name it, that drawing, the placed block's layout
/// by its instances' path from the top cell, "" for the top's own, and the
/// subcell of it by its path in its cell, "" for the layout's own drawing,
/// its cut's net as that drawing names it, and the cell that the drawing is
/// of, by its name, the source layout of every placement of it
/// (report.proto's `FindingVia`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Via {
    pub name: String,
    pub block: String,
    pub subcell: String,
    pub net: String,
    pub cell: String,
}

/// A finding's single cuts that no routing via drew, of one drawing and one
/// net there, as `Via` names them, how many, and the cell that the drawing
/// is of (report.proto's `FindingNet`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unnamed {
    pub block: String,
    pub subcell: String,
    pub net: String,
    pub cuts: usize,
    pub cell: String,
}

/// What holds a cut that the rows drew by its size: its device, as its
/// cell names it, "" of a dummy's region, "X1/MD3" of a placed block's,
/// its unprefixed device name in its own cell (`local_device`), and its
/// terminal (cell.proto's `SizedCut`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sized {
    pub device: String,
    pub local_device: String,
    pub terminal: String,
}

impl Sized {
    /// The reason that accepts a single `layer` cut of it, what holds it and
    /// how to make room for a second: "MD3's source holds one mcon at its
    /// width: widen it for a second".
    pub fn reason(&self, layer: &str) -> String {
        let (what, by, fix) = match self.terminal.as_str() {
            "source" | "drain" => (
                format!("{}'s {}", self.device, self.terminal),
                "width",
                "widen it",
            ),
            "dummy" => (
                "a dummy's region".to_string(),
                "width, its row's end group's",
                "widen that",
            ),
            "butted tap" => (format!("{}'s butted tap", self.device), "width", "widen it"),
            "tap" => (format!("tap row {}", self.device), "length", "lengthen it"),
            head => (
                format!("{}'s head {head}", self.device),
                "width",
                "widen it",
            ),
        };
        format!("{what} holds one {layer} at its {by}: {fix} for a second")
    }
}

/// A connection by one cut: the cut, its layer, its net as the top cell
/// names it, the reason that accepts it, a statement's that its net keeps
/// single cuts or one that names what holds it where its size sets its
/// cuts, or "", and the via that drew it, where the statement names it,
/// else "", and where nothing accepts it, the routing's via that drew it,
/// where the cell records it (`drawn`); and the drawing that drew it, the
/// cell's path, its name and its scope, its net as that drawing names
/// it (`path`, `cell`, `scope`, `local`), its walk `serial`, its direct
/// `holder` across the cut and overlapping conductors at both ends, and its
/// sized-cut `(local_device, terminal)` when accepted by size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Single {
    pub cut: Rect,
    pub layer: String,
    pub net: String,
    pub why: String,
    pub via: String,
    pub drawn: Option<Via>,
    pub path: String,
    pub cell: String,
    pub scope: String,
    pub local: String,
    pub serial: u64,
    pub holder: Option<usize>,
    pub sized: Option<(String, String)>,
}

/// A finding of the check: its item, where its first single cut's centre
/// is, in um, its words, the routing's vias that drew its single cuts,
/// sorted, each once, those that no via that the cell records drew, by
/// their drawing and their net there, sorted, and the edits of the layouts'
/// statements that would state them, which [`advise`] decides.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub item: String,
    pub x_um: f64,
    pub y_um: f64,
    pub context: String,
    pub vias: Vec<Via>,
    pub unnamed: Vec<Unnamed>,
    pub edits: Vec<Edit>,
}

/// The single cuts of an item on nets that their cells state keep them,
/// for a reason: how many, the vias that drew them, where a statement
/// names them, and each cut, in the top cell's frame, by its bottom edge
/// and then its left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stated {
    pub item: String,
    pub cuts: usize,
    pub why: String,
    pub at: Vec<String>,
    pub singles: Vec<Rect>,
}

type LowLayer<'a> = (&'a [(Rect, String)], &'a [Option<usize>], &'a [usize]);

/// Lazily built spatial indices over a layer's conductors to check whether a
/// cut's direct holder holds an overlapping conductor shape belonging to the
/// exact low and high pieces selected by `cut_connections` (so a parent wire,
/// via pad, or pass-through pin merged onto the same piece preserves child
/// ownership, while a separate overlapping parent/sibling piece or an unlanded
/// child cut belongs to the parent).
struct ConductorHolders<'a> {
    lows: HashMap<&'a str, LowLayer<'a>>,
    high_shapes: &'a [(Rect, String)],
    high_holders: &'a [Option<usize>],
    high_pieces: &'a [usize],
    low_indices: HashMap<&'a str, cut_connections::Index>,
    high_index: Option<cut_connections::Index>,
}

impl<'a> ConductorHolders<'a> {
    fn new(
        layer: &'a Layer,
        low_pieces: &'a [(&'a str, Vec<usize>)],
        high_pieces: &'a [usize],
    ) -> ConductorHolders<'a> {
        let mut low_shapes: HashMap<&'a str, &'a [(Rect, String)]> = HashMap::new();
        for (name, shapes) in &layer.lows {
            low_shapes.insert(name.as_str(), shapes.as_slice());
        }
        let mut low_holders: HashMap<&'a str, &'a [Option<usize>]> = HashMap::new();
        for (name, holders) in &layer.low_holders {
            low_holders.insert(name.as_str(), holders.as_slice());
        }
        let low_piece_map: HashMap<&'a str, &'a [usize]> = low_pieces
            .iter()
            .map(|(name, p)| (*name, p.as_slice()))
            .collect();
        let lows = low_shapes
            .into_iter()
            .map(|(name, shapes)| {
                let holders = low_holders.get(name).copied().unwrap_or(&[]);
                let pieces = low_piece_map.get(name).copied().unwrap_or(&[]);
                (name, (shapes, holders, pieces))
            })
            .collect();
        ConductorHolders {
            lows,
            high_shapes: &layer.highs,
            high_holders: &layer.high_holders,
            high_pieces,
            low_indices: HashMap::new(),
            high_index: None,
        }
    }

    fn has_overlapping_from_holder_in_piece(
        index: &cut_connections::Index,
        holders: &[Option<usize>],
        pieces: &[usize],
        selected_piece: usize,
        cut: &Rect,
        expected: usize,
    ) -> bool {
        for i in index.near(cut) {
            if pieces.get(i).copied() == Some(selected_piece)
                && index.rects()[i].overlaps(cut)
                && holders.get(i).copied().flatten() == Some(expected)
            {
                return true;
            }
        }
        false
    }

    fn verify(
        &mut self,
        low_layer: &'a str,
        low_piece: usize,
        high_piece: usize,
        cut: &Rect,
        expected: Option<usize>,
    ) -> Option<usize> {
        let inst = expected?;
        let &(shapes, holders, pieces) = self.lows.get(low_layer)?;
        if holders.len() != shapes.len()
            || pieces.len() != shapes.len()
            || self.high_holders.len() != self.high_shapes.len()
            || self.high_pieces.len() != self.high_shapes.len()
        {
            return None;
        }
        let low_index = self.low_indices.entry(low_layer).or_insert_with(|| {
            let rects: Vec<Rect> = shapes.iter().map(|(r, _)| *r).collect();
            cut_connections::Index::new(&rects)
        });
        if !Self::has_overlapping_from_holder_in_piece(
            low_index, holders, pieces, low_piece, cut, inst,
        ) {
            return None;
        }
        let high_index = self.high_index.get_or_insert_with(|| {
            let rects: Vec<Rect> = self.high_shapes.iter().map(|(r, _)| *r).collect();
            cut_connections::Index::new(&rects)
        });
        Self::has_overlapping_from_holder_in_piece(
            high_index,
            self.high_holders,
            self.high_pieces,
            high_piece,
            cut,
            inst,
        )
        .then_some(inst)
    }
}

/// Each connection by one cut of `layers`, in their order and their
/// connections', with the reason that accepts it: of the statement that
/// names its via, with the via; of the statement that its net keeps single
/// cuts, where its drawing states one; or the size's that sets its cuts,
/// where the rows drew it so; and where none does, the routing's via that
/// drew it, where the cell records it.
pub fn singles(layers: &[Layer], statements: &Statements) -> Vec<Single> {
    let mut found = Vec::new();
    for layer in layers {
        if layer.cuts.is_empty() {
            continue;
        }
        let rects: Vec<Rect> = layer.cuts.iter().map(|c| c.rect).collect();
        // A layer named below twice is held once, its last, as the Python's
        // dict held it, in its first's place.
        let mut lows: Vec<(&str, Vec<(Rect, &str)>)> = Vec::new();
        for (name, shapes) in &layer.lows {
            let shapes: Vec<(Rect, &str)> =
                shapes.iter().map(|(r, net)| (*r, net.as_str())).collect();
            match lows.iter_mut().find(|(n, _)| *n == name.as_str()) {
                Some(found) => found.1 = shapes,
                None => lows.push((name.as_str(), shapes)),
            }
        }
        let lows: Vec<(&str, &[(Rect, &str)])> =
            lows.iter().map(|(n, s)| (*n, s.as_slice())).collect();
        let highs: Vec<(Rect, &str)> = layer
            .highs
            .iter()
            .map(|(r, net)| (*r, net.as_str()))
            .collect();
        let conns = cut_connections::connections_with_pieces(&rects, &lows, &highs);
        let mut conductor_holders =
            ConductorHolders::new(layer, &conns.low_pieces, &conns.high_pieces);
        for conn in conns.connections {
            if conn.members.len() != 1 {
                continue;
            }
            let cut = &layer.cuts[conn.members[0]];
            let key = (
                cut.path.clone(),
                cut.scope.clone(),
                layer.name.clone(),
                cut.rect,
            );
            let (via, mut why, mut origin_serial) = match statements.named.get(&key) {
                Some((via, why)) => (
                    via.clone(),
                    why.clone(),
                    statements.origins.named_serial.get(&key).copied(),
                ),
                None => {
                    let path_key = (cut.path.clone(), cut.scope.clone());
                    let why = statements
                        .stated
                        .get(&path_key)
                        .and_then(|nets| nets.get(&cut.net))
                        .cloned()
                        .unwrap_or_default();
                    let serial = if why.is_empty() {
                        None
                    } else {
                        statements
                            .origins
                            .stated_serial
                            .get(&path_key)
                            .and_then(|nets| nets.get(&cut.net).copied())
                    };
                    (String::new(), why, serial)
                }
            };
            let mut sized_info = None;
            if why.is_empty()
                && let Some(sized) = statements.sized.get(&key)
            {
                why = sized.reason(&layer.name);
                sized_info = Some((sized.local_device.clone(), sized.terminal.clone()));
                origin_serial = statements.origins.sized_serial.get(&key).copied();
            }
            let drawn = if why.is_empty() {
                statements.vias.get(&key).cloned()
            } else {
                None
            };
            // When statement origin serials are tracked, require the accepting
            // statement to belong to the exact same placement visit as the cut
            // (guarding against flattened-path collisions like `"a/b"` vs `"a" -> "b"`).
            let origin_ok =
                why.is_empty() || !statements.origins.tracked || origin_serial == Some(cut.serial);
            let holder = if origin_ok {
                conductor_holders.verify(
                    conn.low_layer,
                    conn.low_piece,
                    conn.high_piece,
                    &cut.rect,
                    cut.holder,
                )
            } else {
                None
            };
            found.push(Single {
                cut: cut.rect,
                layer: layer.name.clone(),
                net: cut.named.clone(),
                why,
                via,
                drawn,
                path: cut.path.clone(),
                cell: cut.cell.clone(),
                scope: cut.scope.clone(),
                local: cut.net.clone(),
                serial: cut.serial,
                holder,
                sized: sized_info,
            });
        }
    }
    found
}

/// The redundant cuts' findings of `layers`, of a finished cell whose
/// cells state `statements`: an item for each net and cut layer with a
/// connection by one cut, at its first from the bottom left, by item, with
/// the routing's vias that drew its cuts; and apart, the items whose single
/// cuts their cells accept, on nets that they state keep them or by the
/// size that sets them, by item and the reason, each with how many, the
/// vias that drew them and the cuts.
pub fn findings(layers: &[Layer], statements: &Statements) -> (Vec<Finding>, Vec<Stated>) {
    let (found, stated) = findings_with_singles(layers, statements);
    (found, stated.into_iter().map(|(s, _)| s).collect())
}

/// As [`findings`], returning each stated answer alongside its participating
/// [`Single`] connections for holder and drawing provenance.
pub fn findings_with_singles(
    layers: &[Layer],
    statements: &Statements,
) -> (Vec<Finding>, Vec<(Stated, Vec<Single>)>) {
    let by_name: HashMap<&str, &Layer> = layers.iter().map(|l| (l.name.as_str(), l)).collect();
    let mut by_item: BTreeMap<String, Vec<Single>> = BTreeMap::new();
    let mut stated: BTreeMap<(String, String), Vec<Single>> = BTreeMap::new();
    for single in singles(layers, statements) {
        let item = signoff_checks::item_keys::format_net_layer(&single.net, &single.layer);
        if single.why.is_empty() {
            by_item.entry(item).or_default().push(single);
        } else {
            stated
                .entry((item, single.why.clone()))
                .or_default()
                .push(single);
        }
    }
    let mut result = Vec::new();
    for (item, mut these) in by_item {
        these.sort_by_key(|s| (s.cut.y0, s.cut.x0));
        let first = &these[0];
        let cut = by_name[first.layer.as_str()];
        let between = format!("between {} and {}", cut.below.join(" or "), cut.above);
        let context = if these.len() == 1 {
            format!("a connection by one {}, {between}", first.layer)
        } else {
            format!(
                "{} connections by one {}, {between}",
                these.len(),
                first.layer
            )
        };
        let vias: BTreeSet<&Via> = these.iter().filter_map(|s| s.drawn.as_ref()).collect();
        let mut by_net: BTreeMap<(&str, &str, &str), (usize, &str)> = BTreeMap::new();
        for s in these.iter().filter(|s| s.drawn.is_none()) {
            by_net
                .entry((s.path.as_str(), s.scope.as_str(), s.local.as_str()))
                .or_insert((0, s.cell.as_str()))
                .0 += 1;
        }
        let unnamed = by_net
            .into_iter()
            .map(|((block, subcell, net), (cuts, cell))| Unnamed {
                block: block.to_string(),
                subcell: subcell.to_string(),
                net: net.to_string(),
                cuts,
                cell: cell.to_string(),
            })
            .collect();
        result.push(Finding {
            item,
            x_um: python_format::true_divide(first.cut.cx(), 1000),
            y_um: python_format::true_divide(first.cut.cy(), 1000),
            context,
            vias: vias.into_iter().cloned().collect(),
            unnamed,
            edits: Vec::new(),
        });
    }
    let answers = stated
        .into_iter()
        .map(|((item, why), singles)| {
            let at: BTreeSet<&str> = singles
                .iter()
                .map(|s| s.via.as_str())
                .filter(|v| !v.is_empty())
                .collect();
            let mut cuts: Vec<Rect> = singles.iter().map(|s| s.cut).collect();
            cuts.sort_by_key(|r| (r.y0, r.x0));
            (
                Stated {
                    item,
                    cuts: singles.len(),
                    why,
                    at: at.into_iter().map(str::to_owned).collect(),
                    singles: cuts,
                },
                singles,
            )
        })
        .collect();
    (result, answers)
}

#[cfg(test)]
#[path = "redundant_cuts_tests.rs"]
mod tests;
