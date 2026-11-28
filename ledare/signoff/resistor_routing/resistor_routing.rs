//! The routing over resistors' check of a finished cell: another net's
//! conductor over or under a resistor's body, of the classes whose every
//! resistor the PDK asks it of, matched or not, in the sign-off report's
//! findings (G4 of docs/proposals/done/pdk_rules.md). The sign-off program runs
//! it on a cell's shapes (signoff/cells, `Cells::resistor_routing`); its tests
//! of cells read this package's fixtures (resistor_routing_fixtures_test.rs;
//! proposals/layout_in_rust.md, step 15j).
//!
//! SKY130's rcx.rst says that "Routing and placement of devices over or under
//! Precision resistors (xhrpoly_X_X) should be avoided", as their coupling "is
//! not included in layout RCX", a guideline that no deck checks; its periphery
//! rules' rpm.1b to rpm.1f name res_high_po's five widths so. The check reads
//! the cell flat, its children's shapes with its own, each resistor's strips as
//! signoff/passive_units.py recognises them, as the matching test does, a
//! strip's body between its heads, of every resistor of a class that the PDK's
//! answer names (`limits.classes`):
//!
//! - a conductor over or under a body is a shape of a net on a layer that cuts
//!   join, its metals, a MIM capacitor's top plate, and diffusion, taps and
//!   poly, as GF180MCU's MP.10 names "metal, poly or salicided diffusion",
//!   which no channel's diffusion and no resistor's body is, having none;
//! - another net's is one on none of the resistor's terminals, a, b and its
//!   body, as the cell names them, a placed block's by the nets that its
//!   instance joins its ports to (`cell.Nets`);
//! - an item is a resistor, a placed block's by the path of its instances,
//!   "X1:R1", as every check names a device, its ends on two nets or shorted as
//!   a dummy's, whose body couples to what crosses it all the same, a finding
//!   where any of its strips' area lies over or under another net's conductor,
//!   with how much of its worst strip's area and on which layers and nets. The
//!   check holds a rule with no figure, as the well bias does: rcx.rst gives
//!   none, and any of a body's area under another net's wire is the routing
//!   that it asks to avoid, so the check accepts none, where the matching
//!   test's no unrelated conductors, of matched devices, accepts 1 % of their
//!   area.
//!
//! The descriptor's answer says what it holds: the classes (`limits`); a hazard
//! that a deck answers is DRC's, and one that is unchecked the report lists
//! without a finding.
//!
//! The caller, the sign-off program's cells (`signoff_cells::Cells`,
//! signoff/cells/matched.rs), gives the held resistors' strips (`Strip`), each
//! by its item with its own nets, and the cell's conductors (`Conductor`), each
//! with its net as the top cell names it, as the cells' tree's `Nets` resolve
//! it, all read of the cells' message. A strip's conductors are those whose
//! rectangles meet its body, found by the crate `meeting`'s sweep, so that a
//! cell of many strips and conductors costs their counts and the pairs that
//! meet, not their product (`each_strip_reads_the_conductors_near_it`,
//! `long_conductors_apart_cost_their_count`). A share is Python's int division
//! of the union's area by the body's, rounded once, as the Python divided it.
//!
//! Names are the message's text, compared and ordered as their UTF-8 bytes,
//! which order as their code points do; a finding comes back as its item, place
//! and words, of which the caller makes the report's finding, of its item's
//! resistor (`devices`), so that the sign-off view can show it. (Before step 15j
//! the Python called the crate too, its text crossing as "surrogatepass" wrote
//! it, which is why names are bytes.)

use std::collections::{BTreeMap, BTreeSet};

use geometry::Rect;
use num_bigint::BigUint;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "routing_over_resistors";

/// The conductors that lie under a strip, in the field beside it.
const BELOW: [&str; 2] = ["diff", "tap"];

/// A name, an item's or a net's, as its bytes, which the program's cells
/// give as the message's text, protobuf's UTF-8.
pub type Text = Vec<u8>;

/// A held resistor's strip: its device as an item names it, its body, and
/// the nets of the resistor's terminals, as the top cell names them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strip {
    pub item: Text,
    pub body: Rect,
    pub own: BTreeSet<Text>,
}

/// A conductor of the cell, flat: its layer, its rectangle, and its net as
/// the top cell names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conductor {
    pub layer: String,
    pub rect: Rect,
    pub net: Text,
}

/// A finding of the check: its item, where its worst strip's centre is, in
/// um, and its words, of which the Python makes its message.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub item: Text,
    pub x_um: f64,
    pub y_um: f64,
    pub context: Text,
}

/// The union of a strip's covered parts, whose area passed 128 bits, which
/// the Python's `union_area` refused (OverflowError).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AreaPast128Bits;

/// An item's worst strip so far: its share, its words and its body.
type Worst = (f64, Text, Rect);

/// A share of a percentage in words, to three significant digits at most,
/// as Python's ".3g" writes it.
fn share_words(value: f64) -> String {
    format!("{} %", python_format::format_general(value, 3))
}

/// `100 * covered / area` as Python divides its ints: rounded once, of
/// ints of 136 bits at most.
fn share(covered: i128, area: u128) -> f64 {
    let covered = BigUint::try_from(covered).expect("an area isn't negative");
    signoff_exact::divided(&(covered * 100u8), &BigUint::from(area))
}

/// The routing over resistors' findings of `strips`, the held resistors'
/// of a finished cell, against the cell's `conductors`, in the order of
/// `layers`, those under the metals first, then the wires: each item over
/// or under one of whose strips another net's conductor lies, its worst
/// strip's, worst first, then by item. A strip's union of covered parts
/// past 128 bits is refused, at that strip, as the Python refused it.
pub fn findings(
    strips: &[Strip],
    conductors: &[Conductor],
    layers: &[String],
) -> Result<Vec<Finding>, AreaPast128Bits> {
    let bodies: Vec<Rect> = strips.iter().map(|s| s.body).collect();
    let rects: Vec<Rect> = conductors.iter().map(|c| c.rect).collect();
    // Each strip's conductors of other nets over its body, kept as the
    // sweep finds them, each strip's then in their order, so that a strip
    // under many of its own nets' holds none of them
    // (`own_nets_are_never_kept`).
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); strips.len()];
    let steps = meeting::each(&bodies, &rects, 0, |i, k| {
        counted(1);
        let (strip, c) = (&strips[i], &conductors[k]);
        if !strip.own.contains(&c.net) && c.rect.overlaps(&strip.body) {
            kept();
            near[i].push(k);
        }
    });
    counted(steps);
    for held in &mut near {
        held.sort_unstable();
    }
    let mut worst: BTreeMap<&[u8], Worst> = BTreeMap::new();
    for (strip, near) in strips.iter().zip(near) {
        let body = strip.body;
        let mut crossing: BTreeMap<&str, BTreeSet<&[u8]>> = BTreeMap::new();
        let mut covered: Vec<Rect> = Vec::new();
        for c in near.into_iter().map(|k| &conductors[k]) {
            covered.push(Rect {
                x0: c.rect.x0.max(body.x0),
                y0: c.rect.y0.max(body.y0),
                x1: c.rect.x1.min(body.x1),
                y1: c.rect.y1.min(body.y1),
            });
            crossing
                .entry(c.layer.as_str())
                .or_default()
                .insert(c.net.as_slice());
        }
        if covered.is_empty() {
            continue;
        }
        let union = geometry::union_area(&covered).ok_or(AreaPast128Bits)?;
        let share = share(union, body.wide_area());
        if worst
            .get(strip.item.as_slice())
            .is_some_and(|(held, ..)| *held >= share)
        {
            continue;
        }
        // A strip lies over diffusion and taps, and under the rest.
        let mut sides: Vec<Text> = Vec::new();
        for (side, below) in [("under", false), ("over", true)] {
            if !crossing.keys().any(|layer| BELOW.contains(layer) == below) {
                continue;
            }
            let named: Vec<Text> = layers
                .iter()
                .filter(|layer| {
                    crossing.contains_key(layer.as_str())
                        && BELOW.contains(&layer.as_str()) == below
                })
                .map(|layer| {
                    let nets: Vec<&[u8]> = crossing[layer.as_str()].iter().copied().collect();
                    let mut words = format!("{layer} of ").into_bytes();
                    words.extend(nets.join(&b", "[..]));
                    words
                })
                .collect();
            let mut words = format!("{side} ").into_bytes();
            words.extend(named.join(&b" and "[..]));
            sides.push(words);
        }
        let mut context = format!("{} of a strip's body ", share_words(share)).into_bytes();
        context.extend(sides.join(&b" and "[..]));
        worst.insert(strip.item.as_slice(), (share, context, body));
    }
    let mut ranked: Vec<(&[u8], Worst)> = worst.into_iter().collect();
    ranked.sort_by(|(a, (sa, ..)), (b, (sb, ..))| {
        (-sa)
            .partial_cmp(&-sb)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.cmp(b))
    });
    Ok(ranked
        .into_iter()
        .map(|(item, (_, context, body))| Finding {
            item: item.to_vec(),
            x_um: python_format::true_divide(body.cx(), 1000),
            y_um: python_format::true_divide(body.cy(), 1000),
            context,
        })
        .collect())
}

#[cfg(test)]
thread_local! {
    /// How many steps the sweep took and conductors were held to a strip,
    /// for the count tests.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many pairs of a strip and a conductor have been kept, for
    /// `own_nets_are_never_kept`.
    static KEPT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn kept() {
    #[cfg(test)]
    KEPT.with(|c| c.set(c.get() + 1));
}

#[cfg_attr(not(test), allow(unused_variables))]
fn counted(steps: usize) {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + steps));
}

#[cfg(test)]
#[path = "resistor_routing_tests.rs"]
mod tests;
