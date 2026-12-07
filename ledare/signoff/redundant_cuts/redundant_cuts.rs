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
//!   (`Unnamed`), which a statement of that net in that drawing states;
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

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use geometry::Rect;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "redundant_cuts";

/// A cut of a held layer: the path of the cell that holds it, the scope
/// of the drawing that drew it, its rectangle where it is in the top cell,
/// its net as its cell names it, and as the top cell does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    pub path: String,
    pub scope: String,
    pub rect: Rect,
    pub net: String,
    pub named: String,
}

/// A held cut layer as the check reads it: its name, the layers it joins,
/// below in their order and above, its cuts, and the conductors of each
/// layer below and of the layer above, each with its net as the top cell
/// names it, "" for none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub below: Vec<String>,
    pub above: String,
    pub cuts: Vec<Cut>,
    pub lows: Vec<(String, Vec<(Rect, String)>)>,
    pub highs: Vec<(Rect, String)>,
}

/// What the cells state of single cuts: by each drawing's cell's path and
/// its scope, the nets that it states keep them at every connection, each
/// with its reason; the cuts that the vias that its statements name drew,
/// each by its path, its scope, its layer and its rectangle where it is in
/// the top cell, with the via's name and the reason; the cuts that its rows
/// drew alone by their size, by the same key, each with what holds it, its
/// device and its terminal (`Sized`); the cuts that its routing's vias
/// drew, by the same key, each with its via and its drawing (`Via`); by
/// each drawing's cell's path, its scope and a net there, the vias of that
/// net that its statements name (`at`); and the paths of the cells that a
/// procedural layout drew, whose parameters state their single cuts for all
/// their drawings (cell.proto's `Geometry.procedural`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Statements {
    pub stated: HashMap<(String, String), HashMap<String, String>>,
    pub named: HashMap<(String, String, String, Rect), (String, String)>,
    pub sized: HashMap<(String, String, String, Rect), Sized>,
    pub vias: HashMap<(String, String, String, Rect), Via>,
    pub stated_vias: BTreeMap<(String, String, String), BTreeSet<String>>,
    pub procedural: HashSet<String>,
}

/// A routing via that drew a cut: its name in the drawing that drew it, as
/// that drawing's choices name it, that drawing, the placed block's layout
/// by its instances' path from the top cell, "" for the top's own, and the
/// subcell of it by its path in its cell, "" for the layout's own drawing,
/// its cut's net as that drawing names it, and whether a procedural layout
/// drew the block (report.proto's `FindingVia`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Via {
    pub name: String,
    pub block: String,
    pub subcell: String,
    pub net: String,
    pub procedural: bool,
}

/// A finding's single cuts that no routing via drew, of one drawing and one
/// net there, as `Via` names them, and how many; whether a procedural layout
/// drew the block; and the vias of the net that statements already name
/// where a statement of the net whole would state it, which refuses them
/// beside it: the drawing's own of a stick diagram's, each by its name; any
/// drawing's of a procedural layout's, each as its parameters' `at` names it,
/// its drawing's path, `/` and its name, or its name alone of the layout's
/// own; sorted (report.proto's `FindingNet`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unnamed {
    pub block: String,
    pub subcell: String,
    pub net: String,
    pub cuts: usize,
    pub procedural: bool,
    pub stated: Vec<String>,
}

/// What holds a cut that the rows drew by its size: its device, as its
/// cell names it, "" of a dummy's region, "X1:MD3" of a placed block's, and
/// its terminal (cell.proto's `SizedCut`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sized {
    pub device: String,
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
/// cell's path and its scope, and its net as that drawing names it
/// (`path`, `scope`, `local`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Single {
    pub cut: Rect,
    pub layer: String,
    pub net: String,
    pub why: String,
    pub via: String,
    pub drawn: Option<Via>,
    pub path: String,
    pub scope: String,
    pub local: String,
}

/// A finding of the check: its item, where its first single cut's centre
/// is, in um, its words, the routing's vias that drew its single cuts,
/// sorted, each once, and those that no via that the cell records drew, by
/// their drawing and their net there, sorted.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub item: String,
    pub x_um: f64,
    pub y_um: f64,
    pub context: String,
    pub vias: Vec<Via>,
    pub unnamed: Vec<Unnamed>,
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
        for (_, members) in cut_connections::connections(&rects, &lows, &highs) {
            if members.len() != 1 {
                continue;
            }
            let cut = &layer.cuts[members[0]];
            let key = (
                cut.path.clone(),
                cut.scope.clone(),
                layer.name.clone(),
                cut.rect,
            );
            let (via, mut why) = match statements.named.get(&key) {
                Some((via, why)) => (via.clone(), why.clone()),
                None => (
                    String::new(),
                    statements
                        .stated
                        .get(&(cut.path.clone(), cut.scope.clone()))
                        .and_then(|nets| nets.get(&cut.net))
                        .cloned()
                        .unwrap_or_default(),
                ),
            };
            if why.is_empty()
                && let Some(sized) = statements.sized.get(&key)
            {
                why = sized.reason(&layer.name);
            }
            let drawn = if why.is_empty() {
                statements.vias.get(&key).cloned()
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
                scope: cut.scope.clone(),
                local: cut.net.clone(),
            });
        }
    }
    found
}

/// The vias of `net` that statements name where a statement of `net` whole
/// in the drawing at `subcell` of the cell at `block` would state it: that
/// drawing's alone, by their names, of a stick diagram's; of a procedural
/// layout's, every drawing's of the cell, whose parameters state a net whole
/// in each, by their `at` entries, a subcell's path, `/` and the name;
/// sorted.
fn stated_at(
    statements: &Statements,
    block: &str,
    subcell: &str,
    net: &str,
    procedural: bool,
) -> Vec<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    for ((at, scope, on), vias) in &statements.stated_vias {
        if at != block || on != net || !(procedural || scope == subcell) {
            continue;
        }
        for via in vias {
            found.insert(if procedural && !scope.is_empty() {
                format!("{scope}/{via}")
            } else {
                via.clone()
            });
        }
    }
    found.into_iter().collect()
}

/// The redundant cuts' findings of `layers`, of a finished cell whose
/// cells state `statements`: an item for each net and cut layer with a
/// connection by one cut, at its first from the bottom left, by item, with
/// the routing's vias that drew its cuts; and apart, the items whose single
/// cuts their cells accept, on nets that they state keep them or by the
/// size that sets them, by item and the reason, each with how many, the
/// vias that drew them and the cuts.
pub fn findings(layers: &[Layer], statements: &Statements) -> (Vec<Finding>, Vec<Stated>) {
    let by_name: HashMap<&str, &Layer> = layers.iter().map(|l| (l.name.as_str(), l)).collect();
    let mut by_item: BTreeMap<String, Vec<Single>> = BTreeMap::new();
    let mut stated: BTreeMap<(String, String), Vec<Single>> = BTreeMap::new();
    for single in singles(layers, statements) {
        let item = format!("{}: {}", single.net, single.layer);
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
        let mut by_net: BTreeMap<(&str, &str, &str), usize> = BTreeMap::new();
        for s in these.iter().filter(|s| s.drawn.is_none()) {
            *by_net
                .entry((s.path.as_str(), s.scope.as_str(), s.local.as_str()))
                .or_default() += 1;
        }
        let unnamed = by_net
            .into_iter()
            .map(|((block, subcell, net), cuts)| {
                let procedural = statements.procedural.contains(block);
                Unnamed {
                    block: block.to_string(),
                    subcell: subcell.to_string(),
                    net: net.to_string(),
                    cuts,
                    procedural,
                    stated: stated_at(statements, block, subcell, net, procedural),
                }
            })
            .collect();
        result.push(Finding {
            item,
            x_um: python_format::true_divide(first.cut.cx(), 1000),
            y_um: python_format::true_divide(first.cut.cy(), 1000),
            context,
            vias: vias.into_iter().cloned().collect(),
            unnamed,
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
            Stated {
                item,
                cuts: singles.len(),
                why,
                at: at.into_iter().map(str::to_owned).collect(),
                singles: cuts,
            }
        })
        .collect();
    (result, answers)
}

#[cfg(test)]
#[path = "redundant_cuts_tests.rs"]
mod tests;
