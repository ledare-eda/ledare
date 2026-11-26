//! The redundant cuts' check of a finished cell, as redundant_cuts.py holds
//! it (proposals/layout_in_rust.md, step 15c): each connection by one cut
//! of a held layer, by net and layer, and, apart, those on nets that their
//! cells state keep single cuts, which redundant_cuts.py calls through the
//! sign-off report's extension, `ledare.signoff._report`.
//!
//! redundant_cuts.py gives each held cut layer's cuts and the conductors
//! below and above it (`Layer`), each net as the cell's `Nets` name it, and
//! what the cells state of single cuts (`Statements`), which it reads of
//! the cells' records, in Python until the Rust cell tree reads them. The
//! connections are the crate `cut_connections`'.
//!
//! Names cross as Python's text as "surrogatepass" writes it, compared and
//! ordered as their bytes, which order as Python's code points do, so that
//! no name that the Python read is refused: `cut_connections` reads a net
//! by an id of its own. A finding and a stated shortfall come back as
//! their fields, of which the Python makes their messages.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use geometry::Rect;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "redundant_cuts";

/// A name, a net's, a path's, a via's or a reason, as Python's text as
/// "surrogatepass" writes it.
pub type Text = Vec<u8>;

/// A cut of a held layer: the path of the cell that holds it, the scope
/// of the drawing that drew it, its rectangle where it is in the top cell,
/// its net as its cell names it, and as the top cell does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    pub path: Text,
    pub scope: Text,
    pub rect: Rect,
    pub net: Text,
    pub named: Text,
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
    pub lows: Vec<(String, Vec<(Rect, Text)>)>,
    pub highs: Vec<(Rect, Text)>,
}

/// What the cells state of single cuts: by each drawing's cell's path and
/// its scope, the nets that it states keep them at every connection, each
/// with its reason; and the cuts that the vias that its statements name
/// drew, each by its path, its scope, its layer and its rectangle where it
/// is in the top cell, with the via's name and the reason.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Statements {
    pub stated: HashMap<(Text, Text), HashMap<Text, Text>>,
    pub named: HashMap<(Text, Text, Text, Rect), (Text, Text)>,
}

/// A connection by one cut: the cut, its layer, its net as the top cell
/// names it, the reason of the statement that its net keeps single cuts,
/// or "", and the via that drew it, where the statement names it, else "".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Single {
    pub cut: Rect,
    pub layer: String,
    pub net: Text,
    pub why: Text,
    pub via: Text,
}

/// A finding of the check: its item, where its first single cut's centre
/// is, in um, and its words.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub item: Text,
    pub x_um: f64,
    pub y_um: f64,
    pub context: String,
}

/// The single cuts of an item on nets that their cells state keep them,
/// for a reason: how many, and the vias that drew them, where a statement
/// names them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stated {
    pub item: Text,
    pub cuts: usize,
    pub why: Text,
    pub at: Vec<Text>,
}

/// Each net of `shapes` by an id of its own for `cut_connections`, which
/// compares nets alone: "" for none, as it reads none.
fn ids<'a>(
    held: &mut HashMap<&'a [u8], String>,
    shapes: &'a [(Rect, Text)],
) -> Vec<(Rect, String)> {
    shapes
        .iter()
        .map(|(r, net)| {
            let next = held.len();
            let id = if net.is_empty() {
                String::new()
            } else {
                held.entry(net.as_slice())
                    .or_insert_with(|| next.to_string())
                    .clone()
            };
            (*r, id)
        })
        .collect()
}

/// Each connection by one cut of `layers`, in their order and their
/// connections', with the reason of the statement that its net keeps single
/// cuts, where its drawing states one, and the via, where the statement
/// names it.
pub fn singles(layers: &[Layer], statements: &Statements) -> Vec<Single> {
    let mut found = Vec::new();
    for layer in layers {
        if layer.cuts.is_empty() {
            continue;
        }
        let rects: Vec<Rect> = layer.cuts.iter().map(|c| c.rect).collect();
        let mut held: HashMap<&[u8], String> = HashMap::new();
        // A layer named below twice is held once, its last, as the Python's
        // dict held it, in its first's place.
        let mut lows: Vec<(&str, Vec<(Rect, String)>)> = Vec::new();
        for (name, shapes) in &layer.lows {
            let shapes = ids(&mut held, shapes);
            match lows.iter_mut().find(|(n, _)| *n == name.as_str()) {
                Some(found) => found.1 = shapes,
                None => lows.push((name.as_str(), shapes)),
            }
        }
        let lows: Vec<(&str, Vec<(Rect, &str)>)> = lows
            .iter()
            .map(|(n, s)| (*n, s.iter().map(|(r, id)| (*r, id.as_str())).collect()))
            .collect();
        let lows: Vec<(&str, &[(Rect, &str)])> =
            lows.iter().map(|(n, s)| (*n, s.as_slice())).collect();
        let highs = ids(&mut held, &layer.highs);
        let highs: Vec<(Rect, &str)> = highs.iter().map(|(r, id)| (*r, id.as_str())).collect();
        for (_, members) in cut_connections::connections(&rects, &lows, &highs) {
            if members.len() != 1 {
                continue;
            }
            let cut = &layer.cuts[members[0]];
            let key = (
                cut.path.clone(),
                cut.scope.clone(),
                layer.name.as_bytes().to_vec(),
                cut.rect,
            );
            let (via, why) = match statements.named.get(&key) {
                Some((via, why)) => (via.clone(), why.clone()),
                None => (
                    Text::new(),
                    statements
                        .stated
                        .get(&(cut.path.clone(), cut.scope.clone()))
                        .and_then(|nets| nets.get(&cut.net))
                        .cloned()
                        .unwrap_or_default(),
                ),
            };
            found.push(Single {
                cut: cut.rect,
                layer: layer.name.clone(),
                net: cut.named.clone(),
                why,
                via,
            });
        }
    }
    found
}

/// The redundant cuts' findings of `layers`, of a finished cell whose
/// cells state `statements`: an item for each net and cut layer with a
/// connection by one cut, at its first from the bottom left, by item; and
/// apart, the items whose single cuts are on nets that their cells state
/// keep them, by item and the statement's reason, each with how many and
/// the vias that drew them.
pub fn findings(layers: &[Layer], statements: &Statements) -> (Vec<Finding>, Vec<Stated>) {
    let by_name: HashMap<&str, &Layer> = layers.iter().map(|l| (l.name.as_str(), l)).collect();
    let mut by_item: BTreeMap<Text, Vec<Single>> = BTreeMap::new();
    let mut stated: BTreeMap<(Text, Text), Vec<Single>> = BTreeMap::new();
    for single in singles(layers, statements) {
        let mut item = single.net.clone();
        item.extend_from_slice(b": ");
        item.extend_from_slice(single.layer.as_bytes());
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
        result.push(Finding {
            item,
            x_um: python_format::true_divide(first.cut.cx(), 1000),
            y_um: python_format::true_divide(first.cut.cy(), 1000),
            context,
        });
    }
    let answers = stated
        .into_iter()
        .map(|((item, why), singles)| {
            let at: BTreeSet<&[u8]> = singles
                .iter()
                .map(|s| s.via.as_slice())
                .filter(|v| !v.is_empty())
                .collect();
            Stated {
                item,
                cuts: singles.len(),
                why,
                at: at.into_iter().map(<[u8]>::to_vec).collect(),
            }
        })
        .collect();
    (result, answers)
}

#[cfg(test)]
#[path = "redundant_cuts_tests.rs"]
mod tests;
