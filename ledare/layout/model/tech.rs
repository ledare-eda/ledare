// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A PDK's layout rules, as layout primitives ask for them: `Tech` of
//! tech.py, which holds a `Tech` of this crate and calls it through
//! ledare.layout._core (proposals/done/rows_in_rust.md, step 5).
//!
//! `Tech` reads the `layout` section of a PDK's descriptor (`LayoutRules`
//! in ledare/pdk/pdk.proto), and the figures of three of the hazards
//! that its `signoff` answers: the latch-up distance from a transistor's
//! diffusion to its tap, by the diffusion's space to an n-well, which the
//! rows keep to and the sign-off check holds a layout to; the metal around
//! a matched device's cuts, which the rows and the resistors draw and the
//! sign-off check holds a layout to; and the limits on the current in wires
//! and cuts and the resistances that the electromigration check reads
//! (ledare/signoff/electromigration), which no layout generator does. A
//! rule the descriptor doesn't have is an error naming it, not a zero.
//!
//! The electromigration figures are quantities, which it reads through the
//! crate `quantity` in the units that its callers take: a column's
//! temperature in °C, a wire's limits in mA per um of its width and a
//! cut's in mA, by the layer's kind, and resistances in ohms. `Tech::new`
//! reads every one, so that a descriptor whose figure lacks its value or
//! its unit, or a limit of the other kind's dimension, is refused where its
//! rules are made, before any check reads it.
//!
//! Its lengths are the descriptor's whole nm, and its arithmetic Python's:
//! a division rounds down (`//`), as Python's of integers does, and a
//! length is compared with a float exactly, as Python compares an int with
//! a float. Where a method's Python returned one of the descriptor's
//! messages, as `layer` and `cut` did, this returns its index, by which
//! tech.py returns the message.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

pub use ledare_literals::quoted;
pub use python_format::format_g;

use pdk_rust_proto::ledare::{
    CurrentLimit, Cut, ElectromigrationRules, Fill, GdsLayer, Layer, LayerResistance, LayoutRules,
    MosClassLayout, MosMarker, Pdk, Rule, electromigration, layer, matched_cuts, tap_distance,
};
use quantity_rust_proto::ledare::Quantity;

/// How the sign-off decks hold a stub of a layer's wide metal, a narrow
/// part of a piece of merged metal that holds metal wide both ways
/// (`Layer.wide_stubs`, `Tech::wide_stubs`): as the layer's other metal,
/// as they space the wide region alone (`Region`); its metal within the
/// wide space of the wide region at the wide space (`Halo`, sky130A's
/// m1.3a, m2.3a, m3.3c and m4.5a); or the whole piece at it (`Whole`,
/// gf180mcuD's MT.2b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WideStubs {
    Region,
    Halo,
    Whole,
}

/// The unit in which a wire's current limits are read, per um of its drawn
/// width, and a cut's, per cut (`CurrentLimit`, whose fields' dimension is
/// "any", as it is its layer's kind's).
pub const PER_WIDTH: &str = "mA/um";
pub const PER_CUT: &str = "mA";

/// The conductors that the electromigration check's network makes nodes
/// of, not wires: a contact on one is a node of its own, where its share of
/// the shape's current enters, so that the shape joins nothing.
pub const NODE_LAYERS: [&str; 3] = ["diff", "tap", "poly"];

/// Why a rule can't be given.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A layer or rule that the descriptor doesn't have, in words that name
    /// it: Python's `TechError`.
    Rules(String),
    /// A descriptor whose grid is 0, to which no length snaps: Python's
    /// division by zero.
    NoGrid,
    /// A length past 64 bits, which Python's integers would hold but no
    /// length of a layout reaches.
    Overflow,
    /// A rule of the tap distance with no step at or below the well space,
    /// which can't be where the steps start at 0 but for a space below 0 or
    /// not a number: Python's index out of its list's range.
    NoStep,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Rules(message) => f.write_str(message),
            Error::NoGrid => f.write_str("integer division or modulo by zero"),
            Error::Overflow => f.write_str("a length past 64 bits"),
            Error::NoStep => f.write_str("list index out of range"),
        }
    }
}

impl std::error::Error for Error {}

/// The Python class that `Tech` raises an [`Error`] as ([`Error::class`]),
/// which each caller raises or words its own way: a rule or a layer that
/// the descriptor lacks the caller's `TechError`, a ValueError; the others
/// Python's own, of the operation that the Python failed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    TechError,
    ZeroDivisionError,
    OverflowError,
    IndexError,
}

impl Class {
    /// The class's name, as a traceback's last line names it.
    pub fn name(self) -> &'static str {
        match self {
            Class::TechError => "TechError",
            Class::ZeroDivisionError => "ZeroDivisionError",
            Class::OverflowError => "OverflowError",
            Class::IndexError => "IndexError",
        }
    }
}

impl Error {
    /// The Python class that `Tech` raises this as; its words are its own
    /// (`Display`).
    pub fn class(&self) -> Class {
        match self {
            Error::Rules(_) => Class::TechError,
            Error::NoGrid => Class::ZeroDivisionError,
            Error::Overflow => Class::OverflowError,
            Error::NoStep => Class::IndexError,
        }
    }
}

/// A rule's error, or the error of the well space that a tap distance's
/// caller measures.
#[derive(Debug, PartialEq)]
pub enum TapError<E> {
    Tech(Error),
    WellSpace(E),
}

impl<E> From<Error> for TapError<E> {
    fn from(error: Error) -> Self {
        TapError::Tech(error)
    }
}

type Result<T> = std::result::Result<T, Error>;

/// A tap distance that the rules allow, with the spaces that it needs,
/// each a (reach, space) pair (`Tech::tap_limits`).
pub type TapLimit = (i64, Vec<(i64, i64)>);

/// How far a layer must enclose another: on every side, and on two
/// opposite sides (the ends).
///
/// Mirrored: `ledare.layout.tech.Enclosure`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enclosure {
    pub sides: i64,
    pub ends: i64,
}

/// The rows' figures that a layout's `allow_min_space` keeps at the PDK's
/// least, a layout's own option, which it states before its rows are drawn:
/// poly to diffusion ("poly") and a step's wider gate ("diff"). The rules
/// are the PDK's alone, so a layout gives its option with each figure that
/// reads it, as the rows' request gives `least_rows` beside the rules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeastRows {
    pub poly: bool,
    pub diff: bool,
}

impl LeastRows {
    /// The figures that `rows` names, by the layers that a statement names
    /// ("poly", "diff"); a layer of no figure keeps none.
    pub fn of<'a>(rows: impl IntoIterator<Item = &'a str>) -> Self {
        let mut least = LeastRows::default();
        for row in rows {
            match row {
                "poly" => least.poly = true,
                "diff" => least.diff = true,
                _ => {}
            }
        }
        least
    }
}

/// The figures that a descriptor may give of a current that reverses,
/// beside the unidirectional one of a steady current, which every source
/// gives (`CurrentLimit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reversing {
    /// Of the average over the direction with the higher peak.
    Bidirectional,
    Rms,
}

impl Reversing {
    pub fn name(self) -> &'static str {
        match self {
            Reversing::Bidirectional => "bidirectional",
            Reversing::Rms => "rms",
        }
    }

    fn of(self, limit: &CurrentLimit) -> Option<&Quantity> {
        match self {
            Reversing::Bidirectional => limit.bidirectional.as_option(),
            Reversing::Rms => limit.rms.as_option(),
        }
    }
}

/// The sets of resistances that a descriptor gives each conductor and cut
/// (`LayerResistance`): typical, and at the extraction's high and low
/// corners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resistances {
    Typical,
    High,
    Low,
}

impl Resistances {
    const ALL: [Resistances; 3] = [Resistances::Typical, Resistances::High, Resistances::Low];

    fn name(self) -> &'static str {
        match self {
            Resistances::Typical => "typical",
            Resistances::High => "high",
            Resistances::Low => "low",
        }
    }

    /// The entry's resistance at this corner, its default, which no
    /// quantity's value reads, where unset.
    fn of(self, entry: &LayerResistance) -> &Quantity {
        match self {
            Resistances::Typical => &entry.typical,
            Resistances::High => &entry.high,
            Resistances::Low => &entry.low,
        }
    }
}

/// `quantity`'s value in `unit`, or an error of `pdk`'s descriptor that
/// names `what`: a quantity without its value or its unit, or of another
/// dimension.
fn read(pdk: &str, quantity: &Quantity, unit: &str, what: impl FnOnce() -> String) -> Result<f64> {
    quantity::value_in(quantity, unit)
        .map_err(|error| Error::Rules(format!("{pdk}'s descriptor's {}: {error}", what())))
}

/// The temperature of each column of `limits`, in °C, having read each of
/// their figures, so that a figure that the accessors would refuse is
/// refused where the rules are made: a limit in the unit of its layer's
/// kind, a cut's of `cuts` per cut, and every resistance given in ohms. A
/// resistance that an entry doesn't give is an error where it is asked
/// for (`Tech::resistance`).
fn temperatures(
    pdk: &str,
    limits: &ElectromigrationRules,
    cuts: &HashMap<String, usize>,
) -> Result<Vec<f64>> {
    let mut found = Vec::new();
    for column in &limits.columns {
        let celsius = read(pdk, &column.temperature, "degC", || {
            "temperature of a column of electromigration limits, in °C".to_string()
        })?;
        for limit in &column.limits {
            let unit = if cuts.contains_key(&limit.layer) {
                PER_CUT
            } else {
                PER_WIDTH
            };
            let figures = [
                ("unidirectional", Some(&*limit.unidirectional)),
                ("bidirectional", limit.bidirectional.as_option()),
                ("rms", limit.rms.as_option()),
            ];
            for (name, figure) in figures {
                if let Some(figure) = figure {
                    read(pdk, figure, unit, || {
                        format!(
                            "{}'s {name} limit at {} °C, in {unit}",
                            limit.layer,
                            format_g(celsius)
                        )
                    })?;
                }
            }
        }
        found.push(celsius);
    }
    for entry in &limits.resistances {
        for corner in Resistances::ALL {
            if corner.of(entry).value.is_none() && corner.of(entry).unit.is_none() {
                continue;
            }
            read(pdk, corner.of(entry), "ohm", || {
                format!("{}'s {} resistance, in ohms", entry.layer, corner.name())
            })?;
        }
    }
    Ok(found)
}

/// The conductors of `layout`, bottom up, as `Tech::conductors` gives
/// them: each layer that a cut joins from above, and each metal
/// (`LayoutRules.metals`) that one joins from below, in the chain that the
/// cuts make of them, each joined by its cuts to the next one up alone,
/// whatever order the cuts are listed in.
///
/// Refused where a via or a reader of the conductors would go wrong
/// without an error. A via draws pads on the conductors alone, so a cut
/// may join from below no other layer but diffusion, a tap or poly
/// (`NODE_LAYERS`), on which a device draws, a capacitor's top plate
/// (`CapacitorLayout.plate`) or a resistor's head (`ResistorLayout.head`),
/// which its device draws. Every metal is a conductor, which the checks of
/// conductors (`finish`'s among them) read. One cut alone joins a layer
/// from below, as `Tech::stack` finds a via's cuts by its lower layer, and
/// the conductors make one chain, as readers step from one to the next to
/// find the conductor above it and the cut between them. And the metals
/// are conductors one after another in its order, as the routing reads the
/// layers between two metals from them.
fn conductors_of(name: &str, layout: &LayoutRules) -> Result<Vec<String>> {
    let is_metal = |layer: &str| layout.metals.iter().any(|m| m == layer);
    let mut found: Vec<&str> = Vec::new();
    for cut in &layout.cuts {
        let metals = cut.below.iter().filter(|layer| is_metal(layer));
        for layer in metals.chain([&cut.above]) {
            if !found.contains(&layer.as_str()) {
                found.push(layer);
            }
        }
    }
    let drawn: Vec<&str> = NODE_LAYERS
        .into_iter()
        .chain(layout.capacitors.iter().map(|c| c.plate.as_str()))
        .chain(layout.resistors.iter().map(|r| r.head.as_str()))
        .collect();
    for cut in &layout.cuts {
        for below in &cut.below {
            if !found.contains(&below.as_str()) && !drawn.contains(&below.as_str()) {
                return Err(Error::Rules(format!(
                    "{name}'s cut {} joins {below} from below, which no cut joins from above \
                     and which is no metal, diffusion, tap, poly, capacitor's top plate or \
                     resistor's head: a via from it would draw no pad on it",
                    cut.name
                )));
            }
        }
    }
    if let Some(metal) = layout.metals.iter().find(|m| !found.contains(&m.as_str())) {
        return Err(Error::Rules(format!(
            "{name}'s metal {metal} is joined by no cut: it would be no conductor, which the \
             checks of conductors pass over"
        )));
    }
    // Each layer's next one up, by the one cut that joins it from below,
    // as `Tech::stack` and `Tech::cut_between` take the first such cut.
    let mut up: HashMap<&str, &str> = HashMap::new();
    let mut by: HashMap<&str, &str> = HashMap::new();
    for cut in &layout.cuts {
        for below in &cut.below {
            if let Some(other) = by.insert(below.as_str(), cut.name.as_str())
                && other != cut.name
            {
                return Err(Error::Rules(format!(
                    "{name}'s cuts {other} and {} both join {below} from below: one cut alone \
                     may, as a via's cuts are found from its lower layer and the conductors \
                     make one chain",
                    cut.name
                )));
            }
            up.insert(below.as_str(), cut.above.as_str());
        }
    }
    // A descriptor without cuts, as a toy's of a layer or two, has none.
    if found.is_empty() {
        return Ok(Vec::new());
    }
    // Of the conductors, the one that no other is joined up to.
    let bottoms: Vec<&str> = found
        .iter()
        .copied()
        .filter(|c| {
            !up.iter()
                .any(|(below, above)| found.contains(below) && above == c)
        })
        .collect();
    let chain_error = |what: String| {
        Error::Rules(format!(
            "{name}'s cuts don't join its conductors in one chain, each to the next one up: \
             {what}"
        ))
    };
    let &[bottom] = bottoms.as_slice() else {
        return Err(chain_error(if bottoms.is_empty() {
            "every one is joined up to from another, in a loop".to_string()
        } else {
            format!(
                "no cut joins a conductor up to {}, each of which would stand at the bottom",
                bottoms.join(" or ")
            )
        }));
    };
    let mut chain = vec![bottom];
    while let Some(&next) = up.get(chain[chain.len() - 1]) {
        if chain.contains(&next) {
            return Err(chain_error(format!("they loop back to {next}")));
        }
        chain.push(next);
    }
    if chain.len() != found.len() {
        let off: Vec<&str> = found
            .iter()
            .copied()
            .filter(|c| !chain.contains(c))
            .collect();
        return Err(chain_error(format!(
            "{} stand off the chain from {bottom} up",
            off.join(", ")
        )));
    }
    // The routing reads the layers that a via between two metals reaches
    // from the metals between them (`LayoutRules.metals`), which must be
    // the conductors there.
    if let Some(first) = layout.metals.first() {
        let at = chain
            .iter()
            .position(|c| c == first)
            .expect("every metal a conductor");
        let along = chain.get(at..at + layout.metals.len()).is_some_and(|run| {
            run.iter()
                .zip(&layout.metals)
                .all(|(conductor, metal)| conductor == metal)
        });
        if !along {
            return Err(Error::Rules(format!(
                "{name}'s metals, {}, aren't its conductors one after another, {}: the routing \
                 reads the layers between two metals from them",
                layout.metals.join(", "),
                chain.join(", ")
            )));
        }
    }
    Ok(chain.into_iter().map(str::to_string).collect())
}

/// The layers that a MOSFET marker band stands over (contributors), which a
/// marker may adjust under its view and must space from shapes outside it.
const CONTRIBUTOR_LAYERS: [&str; 4] = ["diff", "tap", "poly", "nwell"];

/// Layers drawn directly by the rows or device primitives, which no MOSFET
/// marker may share a name with.
const ROW_DRAWN_LAYERS: [&str; 7] = ["diff", "tap", "poly", "nwell", "nplus", "pplus", "npc"];

fn emitted_gds(gds: &GdsLayer) -> (u16, u16) {
    (gds.layer as u16, gds.datatype as u16)
}

fn layer_gds(
    layout: &LayoutRules,
    layers: &HashMap<String, usize>,
    name: &str,
) -> Option<(i32, i32)> {
    let &index = layers.get(name)?;
    let gds = layout.layers[index].gds.as_option()?;
    Some((gds.layer, gds.datatype))
}

fn same_gds_or_name(
    layout: &LayoutRules,
    layers: &HashMap<String, usize>,
    a: &str,
    b: &str,
) -> bool {
    if a == b {
        return true;
    }
    match (layer_gds(layout, layers, a), layer_gds(layout, layers, b)) {
        (Some(ga), Some(gb)) => ga == gb,
        _ => false,
    }
}

fn unordered<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Whether a marker may change `space_nm` between `layer` and `other`.
fn admitted_marker_space_pair(layer: &str, other: &str) -> bool {
    matches!(
        unordered(layer, other),
        ("diff", "tap") | ("diff", "poly") | ("poly", "tap") | ("diff", "nwell") | ("nwell", "tap")
    )
}

/// Whether a marker may change `enclosure_nm` of `other` by `layer` (directed).
fn admitted_marker_enclosure_pair(layer: &str, other: &str) -> bool {
    layer == "nwell" && matches!(other, "diff" | "tap")
}

/// Whether a marker may change `extension_nm` of `layer` past `other` (directed).
fn admitted_marker_extension_pair(layer: &str, other: &str) -> bool {
    layer == "poly" && other == "diff"
}

/// Validates `LayoutRules.mos_markers` and `LayoutRules.mos_classes` on `pdk`
/// and returns their name indexes.
fn mos_markers_and_classes(
    pdk: &Pdk,
    layers: &HashMap<String, usize>,
) -> Result<(HashMap<String, usize>, HashMap<String, usize>)> {
    let (marker_index, marker_gds) = index_mos_markers(pdk, layers)?;
    check_markers_undrawn(pdk, &marker_gds)?;
    let mut marker_pair_outside: HashMap<(&str, &str), i64> = HashMap::new();
    for marker in &pdk.layout.mos_markers {
        check_marker_layers(pdk, layers, marker)?;
        check_marker_rules(pdk, layers, marker)?;
        check_marker_outside(pdk, layers, marker, &marker_index, &mut marker_pair_outside)?;
        check_marker_coverage(pdk, layers, marker)?;
    }
    let class_index = index_mos_classes(pdk, &marker_index)?;
    Ok((marker_index, class_index))
}

/// Each marker's emitted GDS pair.
type MarkerGds<'a> = HashMap<&'a str, (u16, u16)>;

/// Checks that each marker has a layer of its own, with figures that aren't
/// negative and a GDS pair that no other layer has. Returns the markers' indexes
/// and their GDS pairs.
fn index_mos_markers<'a>(
    pdk: &'a Pdk,
    layers: &HashMap<String, usize>,
) -> Result<(HashMap<String, usize>, MarkerGds<'a>)> {
    let name = &pdk.name;
    let layout = &pdk.layout;
    let mut marker_index: HashMap<String, usize> = HashMap::new();
    let mut marker_gds = MarkerGds::new();
    for (i, marker) in layout.mos_markers.iter().enumerate() {
        if marker.layer.is_empty() {
            return Err(Error::Rules(format!(
                "{name}'s mos_markers[{i}] names no layer"
            )));
        }
        let Some(&layer_i) = layers.get(&marker.layer) else {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} is not in layout.layers",
                quoted(&marker.layer)
            )));
        };
        if marker_index.insert(marker.layer.clone(), i).is_some() {
            return Err(Error::Rules(format!(
                "{name}'s layout rules list MOSFET marker {} more than once",
                quoted(&marker.layer)
            )));
        }
        check_marker_figures(name, marker)?;
        let pair = marker_gds_pair(name, marker, &layout.layers[layer_i])?;
        check_gds_pair_unshared(pdk, marker, pair)?;
        marker_gds.insert(marker.layer.as_str(), pair);
    }
    Ok((marker_index, marker_gds))
}

/// Checks that the marker's own figures aren't negative and its cites not blank.
fn check_marker_figures(name: &str, marker: &MosMarker) -> Result<()> {
    if marker.diffusion_enclosure_nm < 0 {
        return Err(Error::Rules(format!(
            "{name}'s MOSFET marker {} has a negative diffusion_enclosure_nm",
            quoted(&marker.layer)
        )));
    }
    if marker.poly_enclosure_nm < 0 {
        return Err(Error::Rules(format!(
            "{name}'s MOSFET marker {} has a negative poly_enclosure_nm",
            quoted(&marker.layer)
        )));
    }
    if marker.uncontacted_nm < 0 {
        return Err(Error::Rules(format!(
            "{name}'s MOSFET marker {} has a negative uncontacted_nm",
            quoted(&marker.layer)
        )));
    }
    if marker.cites.iter().any(|c| c.trim().is_empty()) {
        return Err(Error::Rules(format!(
            "{name}'s MOSFET marker {} has a blank entry in cites",
            quoted(&marker.layer)
        )));
    }
    Ok(())
}

/// The GDS pair of the marker's layer `layer_def`, which must also have a
/// spacing.
fn marker_gds_pair(name: &str, marker: &MosMarker, layer_def: &Layer) -> Result<(u16, u16)> {
    if layer_def.min_space_nm <= 0 {
        return Err(Error::Rules(format!(
            "{name}'s MOSFET marker {} must have min_space_nm above 0",
            quoted(&marker.layer)
        )));
    }
    let Some(gds) = layer_def.gds.as_option() else {
        return Err(Error::Rules(format!(
            "{name}'s MOSFET marker {} has no GDS mapping",
            quoted(&marker.layer)
        )));
    };
    let (Ok(gds_layer), Ok(gds_datatype)) = (u16::try_from(gds.layer), u16::try_from(gds.datatype))
    else {
        return Err(Error::Rules(format!(
            "{name}'s MOSFET marker {} has an out-of-range GDS mapping {}/{}",
            quoted(&marker.layer),
            gds.layer,
            gds.datatype
        )));
    };
    Ok((gds_layer, gds_datatype))
}

/// Checks that no other layer's emitted drawing, pin, or label GDS pair is
/// `pair`, the marker's.
fn check_gds_pair_unshared(pdk: &Pdk, marker: &MosMarker, pair: (u16, u16)) -> Result<()> {
    let name = &pdk.name;
    let layout = &pdk.layout;
    for other in &layout.layers {
        if other.name == marker.layer {
            continue;
        }
        let other_drawing = other.gds.as_option().map_or((0u16, 0u16), emitted_gds);
        if other_drawing == pair {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} shares GDS {}/{} with layer {}",
                quoted(&marker.layer),
                pair.0,
                pair.1,
                quoted(&other.name)
            )));
        }
        if let Some(pin) = other.pin.as_option()
            && emitted_gds(pin) == pair
        {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} shares GDS {}/{} with layer {}'s pin mapping",
                quoted(&marker.layer),
                pair.0,
                pair.1,
                quoted(&other.name)
            )));
        }
        if let Some(label) = other.label.as_option()
            && emitted_gds(label) == pair
        {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} shares GDS {}/{} with layer {}'s label mapping",
                quoted(&marker.layer),
                pair.0,
                pair.1,
                quoted(&other.name)
            )));
        }
    }
    Ok(())
}

/// What the descriptor draws besides the markers, each with the first thing that
/// draws it, as messages name it.
#[derive(Default)]
struct DrawnElsewhere {
    names: HashMap<String, String>,
    gds: HashMap<(u16, u16), String>,
}

impl DrawnElsewhere {
    fn of(pdk: &Pdk) -> Self {
        let mut drawn = DrawnElsewhere::default();
        drawn.add_layout(&pdk.layout);
        drawn.add_fill(&pdk.verification.fill);
        drawn
    }

    fn add_name(&mut self, layer_name: &str, what: String) {
        if !layer_name.is_empty() {
            self.names.entry(layer_name.to_string()).or_insert(what);
        }
    }

    /// Adds what the rows, the routing, the passives and the layout's own marks
    /// draw.
    fn add_layout(&mut self, layout: &LayoutRules) {
        for l in ROW_DRAWN_LAYERS {
            self.add_name(l, "the rows".to_string());
        }
        for m in &layout.metals {
            self.add_name(m, "layout.metals".to_string());
        }
        for c in &layout.cuts {
            self.add_name(&c.name, format!("cut {}", quoted(&c.name)));
            for b in &c.below {
                self.add_name(b, format!("cut {}", quoted(&c.name)));
            }
            self.add_name(&c.above, format!("cut {}", quoted(&c.name)));
            for e in &c.end_pad_layers {
                self.add_name(e, format!("cut {}", quoted(&c.name)));
            }
        }
        for r in &layout.resistors {
            let what = format!("resistor {}", quoted(&r.cell));
            self.add_name(&r.head, what.clone());
            self.add_name(&r.body, what.clone());
            for m in &r.markers {
                self.add_name(&m.layer, what.clone());
            }
        }
        for c in &layout.capacitors {
            let what = format!("capacitor {}", quoted(&c.cell));
            self.add_name(&c.plate, what.clone());
            self.add_name(&c.bottom, what.clone());
            self.add_name(&c.plate_cut, what.clone());
            for m in &c.markers {
                self.add_name(&m.layer, what.clone());
            }
            if !c.length_marker.layer.is_empty() {
                self.add_name(&c.length_marker.layer, what);
            }
        }
        for d in &layout.diodes {
            let what = format!("diode {}", quoted(&d.cell));
            self.add_name(&d.implant, what.clone());
            self.add_name(&d.well, what.clone());
            for m in &d.markers {
                self.add_name(&m.layer, what.clone());
            }
        }
        self.add_name(&layout.fill_exclusion, "layout.fill_exclusion".to_string());
        for s in &layout.stated_fill_exclusions {
            self.add_name(s, "layout.stated_fill_exclusions".to_string());
        }
        self.add_name(&layout.latchup_mark, "layout.latchup_mark".to_string());
        for m in &layout.intervening_rows.markers {
            self.add_name(&m.layer, "layout.intervening_rows".to_string());
        }
    }

    /// Adds what the fill draws. Fill boundaries keep fill away from a layer
    /// rather than drawing it, so they are left out.
    fn add_fill(&mut self, fill: &Fill) {
        for fl in &fill.layers {
            let what = format!("fill layer {}", quoted(&fl.layer));
            self.add_name(&fl.layer, what.clone());
            self.add_name(&fl.extracted_as, what.clone());
            if let Some(g) = fl.gds.as_option() {
                self.gds
                    .entry(emitted_gds(g))
                    .or_insert_with(|| what.clone());
            }
            if let Some(b) = fl.block.as_option() {
                self.gds
                    .entry(emitted_gds(b))
                    .or_insert_with(|| format!("fill block of {}", quoted(&fl.layer)));
            }
        }
        for fm in &fill.marks {
            let what = format!("fill mark {}", quoted(&fm.name));
            for k in &fm.keeps {
                self.add_name(k, what.clone());
            }
            if let Some(g) = fm.gds.as_option() {
                self.gds.entry(emitted_gds(g)).or_insert(what);
            }
        }
    }
}

/// Checks that nothing else in the descriptor draws a marker's layer (by name or
/// emitted GDS pair).
fn check_markers_undrawn(pdk: &Pdk, marker_gds: &MarkerGds<'_>) -> Result<()> {
    if pdk.layout.mos_markers.is_empty() {
        return Ok(());
    }
    let name = &pdk.name;
    let layout = &pdk.layout;
    let drawn = DrawnElsewhere::of(pdk);
    for marker in &layout.mos_markers {
        if let Some(what) = drawn.names.get(marker.layer.as_str()) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} is already drawn by {what}",
                quoted(&marker.layer)
            )));
        }
        let pair = marker_gds[marker.layer.as_str()];
        if let Some(what) = drawn.gds.get(&pair) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} (GDS {}/{}) is already drawn by {what}",
                quoted(&marker.layer),
                pair.0,
                pair.1
            )));
        }
    }
    Ok(())
}

/// Checks the marker's overrides of layers' figures: each of a layer that it may
/// change, once, and of a figure that it may change there.
fn check_marker_layers(
    pdk: &Pdk,
    layers: &HashMap<String, usize>,
    marker: &MosMarker,
) -> Result<()> {
    let name = &pdk.name;
    let m = marker.layer.as_str();
    let mut seen_override_layers: HashSet<&str> = HashSet::new();
    for ml in &marker.layers {
        if !layers.contains_key(&ml.name) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} overrides unknown layer {}",
                quoted(m),
                quoted(&ml.name)
            )));
        }
        if !seen_override_layers.insert(ml.name.as_str()) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} lists layer {} more than once",
                quoted(m),
                quoted(&ml.name)
            )));
        }
        if !CONTRIBUTOR_LAYERS.contains(&ml.name.as_str()) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} may not change figures of layer {}",
                quoted(m),
                quoted(&ml.name)
            )));
        }
        if ml.min_width_nm < 0 || ml.min_space_nm < 0 {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} has a negative figure for layer {}",
                quoted(m),
                quoted(&ml.name)
            )));
        }
        if ml.name == "nwell" && ml.min_width_nm > 0 {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} may not change nwell min_width_nm",
                quoted(m)
            )));
        }
        if ml.min_width_nm == 0 && ml.min_space_nm == 0 {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {}'s entry for layer {} sets neither width nor space",
                quoted(m),
                quoted(&ml.name)
            )));
        }
    }
    Ok(())
}

/// Checks the marker's overrides of pair rules: each of known layers, once, and
/// of fields that it may change for them.
fn check_marker_rules(
    pdk: &Pdk,
    layers: &HashMap<String, usize>,
    marker: &MosMarker,
) -> Result<()> {
    let name = &pdk.name;
    let m = marker.layer.as_str();
    let mut seen_rule_pairs: HashSet<(&str, &str)> = HashSet::new();
    let mut seen_spaces: HashMap<(&str, &str), i64> = HashMap::new();
    for r in &marker.rules {
        if !layers.contains_key(&r.layer) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} rule names unknown layer {}",
                quoted(m),
                quoted(&r.layer)
            )));
        }
        if !layers.contains_key(&r.other) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} rule names unknown layer {}",
                quoted(m),
                quoted(&r.other)
            )));
        }
        if !seen_rule_pairs.insert((r.layer.as_str(), r.other.as_str())) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} lists pair rule ({}, {}) more than once",
                quoted(m),
                quoted(&r.layer),
                quoted(&r.other)
            )));
        }
        if r.end_enclosure_nm.is_some() {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} may not change end_enclosure_nm for ({}, {})",
                quoted(m),
                quoted(&r.layer),
                quoted(&r.other)
            )));
        }
        if r.space_nm.is_none() && r.enclosure_nm.is_none() && r.extension_nm.is_none() {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} rule ({}, {}) sets no field",
                quoted(m),
                quoted(&r.layer),
                quoted(&r.other)
            )));
        }
        if let Some(space) = r.space_nm {
            if space < 0 {
                return Err(Error::Rules(format!(
                    "{name}'s MOSFET marker {} has a negative space_nm for ({}, {})",
                    quoted(m),
                    quoted(&r.layer),
                    quoted(&r.other)
                )));
            }
            if !admitted_marker_space_pair(&r.layer, &r.other) {
                return Err(Error::Rules(format!(
                    "{name}'s MOSFET marker {} may not change space_nm for ({}, {})",
                    quoted(m),
                    quoted(&r.layer),
                    quoted(&r.other)
                )));
            }
            let pair = unordered(&r.layer, &r.other);
            if let Some(&prev) = seen_spaces.get(&pair)
                && prev != space
            {
                return Err(Error::Rules(format!(
                    "{name}'s MOSFET marker {} gives conflicting spaces ({prev} and {space}) \
                     between {} and {}",
                    quoted(m),
                    quoted(pair.0),
                    quoted(pair.1)
                )));
            }
            seen_spaces.insert(pair, space);
        }
        check_marker_enclosure_and_extension(name, m, r)?;
    }
    Ok(())
}

/// Checks that the marker `m` may change the enclosure and the extension that
/// its rule `r` gives, and that they aren't negative.
fn check_marker_enclosure_and_extension(name: &str, m: &str, r: &Rule) -> Result<()> {
    if let Some(enclosure) = r.enclosure_nm {
        if enclosure < 0 {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} has a negative enclosure_nm for ({}, {})",
                quoted(m),
                quoted(&r.layer),
                quoted(&r.other)
            )));
        }
        if !admitted_marker_enclosure_pair(&r.layer, &r.other) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} may not change enclosure_nm for ({}, {})",
                quoted(m),
                quoted(&r.layer),
                quoted(&r.other)
            )));
        }
    }
    if let Some(extension) = r.extension_nm {
        if extension < 0 {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} has a negative extension_nm for ({}, {})",
                quoted(m),
                quoted(&r.layer),
                quoted(&r.other)
            )));
        }
        if !admitted_marker_extension_pair(&r.layer, &r.other) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} may not change extension_nm for ({}, {})",
                quoted(m),
                quoted(&r.layer),
                quoted(&r.other)
            )));
        }
    }
    Ok(())
}

/// Checks the marker's outside spaces: admitted layers, positivity, no
/// duplicates, and marker-pair symmetry with those of the markers before it,
/// which `marker_pair_outside` holds.
fn check_marker_outside<'a>(
    pdk: &Pdk,
    layers: &HashMap<String, usize>,
    marker: &'a MosMarker,
    marker_index: &HashMap<String, usize>,
    marker_pair_outside: &mut HashMap<(&'a str, &'a str), i64>,
) -> Result<()> {
    let name = &pdk.name;
    let layout = &pdk.layout;
    let m = marker.layer.as_str();
    let mut seen_outside: HashSet<&str> = HashSet::new();
    for o in &marker.outside {
        if !layers.contains_key(&o.layer) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} outside space names unknown layer {}",
                quoted(m),
                quoted(&o.layer)
            )));
        }
        if !seen_outside.insert(o.layer.as_str()) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} lists outside space to {} more than once",
                quoted(m),
                quoted(&o.layer)
            )));
        }
        if o.space_nm <= 0 {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} outside space to {} must be above 0",
                quoted(m),
                quoted(&o.layer)
            )));
        }
        let is_other_marker = o.layer != m && marker_index.contains_key(&o.layer);
        let is_contributor_gds = CONTRIBUTOR_LAYERS
            .iter()
            .any(|req| same_gds_or_name(layout, layers, &o.layer, req));
        if !is_contributor_gds && !is_other_marker {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET marker {} may not give an outside space to layer {}",
                quoted(m),
                quoted(&o.layer)
            )));
        }
        if is_other_marker {
            let pair = unordered(m, &o.layer);
            if let Some(&prev) = marker_pair_outside.get(&pair)
                && prev != o.space_nm
            {
                return Err(Error::Rules(format!(
                    "{name}'s MOSFET markers {} and {} give conflicting outside spaces \
                     ({prev} and {}) to each other",
                    quoted(pair.0),
                    quoted(pair.1),
                    o.space_nm
                )));
            }
            marker_pair_outside.insert(pair, o.space_nm);
        }
    }
    Ok(())
}

/// Checks that the marker's outside spaces cover all contributor GDS layers.
///
/// A marker keeps a neighbour's diffusion, taps and poly out of its
/// bands, and its n-wells too where it keeps its PMOS in wells of their
/// own: a well that a marker without own wells shares with rows
/// outside its run crosses its band, and is neither inside nor outside
/// it (proposals/done/mosfet_classes.md, "Step 6 design").
fn check_marker_coverage(
    pdk: &Pdk,
    layers: &HashMap<String, usize>,
    marker: &MosMarker,
) -> Result<()> {
    let name = &pdk.name;
    let layout = &pdk.layout;
    let m = marker.layer.as_str();
    for req in CONTRIBUTOR_LAYERS {
        if req == "nwell" && !marker.own_wells {
            continue;
        }
        let covered = marker
            .outside
            .iter()
            .any(|o| same_gds_or_name(layout, layers, &o.layer, req));
        if !covered {
            let why = if req == "nwell" {
                format!(
                    "{name}'s MOSFET marker {} keeps its PMOS in wells of their own \
                     (own_wells), so it must give a positive outside space for nwell",
                    quoted(m)
                )
            } else {
                format!(
                    "{name}'s MOSFET marker {} must give a positive outside space for {req}",
                    quoted(m)
                )
            };
            return Err(Error::Rules(why));
        }
    }
    Ok(())
}

/// Checks `mos_classes`: valid MOSFET class, at most once, known unique markers,
/// and no two classes with the same marker set. Returns the classes' indexes.
fn index_mos_classes(
    pdk: &Pdk,
    marker_index: &HashMap<String, usize>,
) -> Result<HashMap<String, usize>> {
    let name = &pdk.name;
    let layout = &pdk.layout;
    let device_classes: HashSet<&str> = pdk
        .device_classes
        .iter()
        .map(|dc| dc.name.as_str())
        .collect();
    let mut class_index: HashMap<String, usize> = HashMap::new();
    let mut seen_sets: HashMap<BTreeSet<&str>, &str> = HashMap::new();
    for (i, entry) in layout.mos_classes.iter().enumerate() {
        if !device_classes.contains(entry.device_class.as_str()) {
            return Err(Error::Rules(format!(
                "{name}'s layout.mos_classes[{i}] names unknown MOSFET class {}",
                quoted(&entry.device_class)
            )));
        }
        if class_index.insert(entry.device_class.clone(), i).is_some() {
            return Err(Error::Rules(format!(
                "{name}'s layout rules list MOSFET class {} more than once",
                quoted(&entry.device_class)
            )));
        }
        let mut set: BTreeSet<&str> = BTreeSet::new();
        for m in &entry.markers {
            if !marker_index.contains_key(m) {
                return Err(Error::Rules(format!(
                    "{name}'s MOSFET class {} names unknown marker {}",
                    quoted(&entry.device_class),
                    quoted(m)
                )));
            }
            if !set.insert(m.as_str()) {
                return Err(Error::Rules(format!(
                    "{name}'s MOSFET class {} names marker {} more than once",
                    quoted(&entry.device_class),
                    quoted(m)
                )));
            }
        }
        if let Some(&other) = seen_sets.get(&set) {
            return Err(Error::Rules(format!(
                "{name}'s MOSFET classes {} and {} name the same set of markers",
                quoted(other),
                quoted(&entry.device_class)
            )));
        }
        seen_sets.insert(set, entry.device_class.as_str());
    }
    Ok(class_index)
}

/// Validates `LayoutRules.mos_markers` and `LayoutRules.mos_classes` on `pdk`
/// with the exact structural checks enforced by [`Tech::new`], shared with the
/// compiled-PDK validator (`ledare/pdk/pdk_files_test.py`).
pub fn validate_mos_markers_and_classes(pdk: &Pdk) -> Result<()> {
    let layers: HashMap<String, usize> = pdk
        .layout
        .layers
        .iter()
        .enumerate()
        .map(|(i, layer)| (layer.name.clone(), i))
        .collect();
    mos_markers_and_classes(pdk, &layers).map(|_| ())
}

/// Whether the rows draw a MOSFET class whose `LayoutRules.mos_classes` entry
/// is `entry`: the single predicate shared by the rows' refusal
/// (`Tech::draws_mos_class`) and the rules ledger
/// (`ledare/pdk/rules_index.py`'s `drawable_classes`).
///
/// Every class with a `LayoutRules.mos_classes` entry is drawn.
pub fn draws_mos_class_entry(_entry: &MosClassLayout) -> bool {
    true
}

type RuleIndex = HashMap<String, HashMap<String, usize>>;

#[derive(Clone)]
struct RulesView {
    rules: Vec<Rule>,
    index: RuleIndex,
}

struct Base {
    pdk: Pdk,
    layers: HashMap<String, usize>,
    cuts: HashMap<String, usize>,
    /// By layer, then by the other layer, so that a pair is found without
    /// copying its names.
    rules: RuleIndex,
    conducting: HashSet<String>,
    /// `conductors_of`'s, bottom up.
    conductors: Vec<String>,
    electromigration: ElectromigrationRules,
    /// The temperature of each column of `electromigration`, in °C.
    celsius: Vec<f64>,
    /// By marker layer name -> index in `pdk.layout.mos_markers`.
    mos_markers: HashMap<String, usize>,
    /// By MOSFET class name -> index in `pdk.layout.mos_classes`.
    mos_classes: HashMap<String, usize>,
}

/// The layout rules of a PDK, or a view of them under a set of MOSFET
/// markers (`Tech::under`, `Tech::of_class`).
#[derive(Clone)]
pub struct Tech {
    base: Arc<Base>,
    /// Sorted, deduplicated marker layer names active in this view; empty
    /// for the base rules.
    markers: Vec<String>,
    /// View-overridden layers aligned with `pdk.layout.layers`; `None` for
    /// the base rules.
    layers_view: Option<Vec<Layer>>,
    /// View-overridden pair rules and index; `None` for the base rules.
    rules_view: Option<RulesView>,
    /// Length of an uncontacted region between two gates under this view:
    /// the largest positive `MosMarker.uncontacted_nm` among active markers,
    /// else `Pdk.source_drain.uncontacted_nm`.
    uncontacted_nm: i64,
}

impl Tech {
    /// The rules of `pdk`'s descriptor; an error where it has no layout
    /// rules.
    pub fn new(pdk: Pdk) -> Result<Tech> {
        let layout = &pdk.layout;
        if layout.layers.is_empty() {
            return Err(Error::Rules(format!(
                "{}'s descriptor has no layout rules",
                pdk.name
            )));
        }
        // By name, the last of a name as a Python dict's, though no
        // descriptor names one twice.
        let index = |names: Vec<&String>| -> HashMap<String, usize> {
            names
                .into_iter()
                .enumerate()
                .map(|(i, name)| (name.clone(), i))
                .collect()
        };
        let layers = index(layout.layers.iter().map(|l| &l.name).collect());
        let cuts = index(layout.cuts.iter().map(|c| &c.name).collect());
        let mut rules: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for (i, rule) in layout.rules.iter().enumerate() {
            let others = rules.entry(rule.layer.clone()).or_default();
            others.insert(rule.other.clone(), i);
        }
        let conducting = layout
            .cuts
            .iter()
            .flat_map(|cut| cut.below.iter().chain([&cut.above]))
            .cloned()
            .collect();
        let electromigration = match &pdk.signoff.electromigration.answer {
            Some(electromigration::Answer::Limits(limits)) => (**limits).clone(),
            _ => ElectromigrationRules::default(),
        };
        let celsius = temperatures(&pdk.name, &electromigration, &cuts)?;
        let conductors = conductors_of(&pdk.name, layout)?;
        let (mos_markers, mos_classes) = mos_markers_and_classes(&pdk, &layers)?;
        let uncontacted_nm = pdk.source_drain.uncontacted_nm;
        Ok(Tech {
            base: Arc::new(Base {
                pdk,
                layers,
                cuts,
                rules,
                conducting,
                conductors,
                electromigration,
                celsius,
                mos_markers,
                mos_classes,
            }),
            markers: Vec::new(),
            layers_view: None,
            rules_view: None,
            uncontacted_nm,
        })
    }

    /// A view of this PDK's layout rules under `markers`: where one or more
    /// markers change a figure, the view takes the largest among them in place
    /// of the base figure; every other figure stays the base's. An empty set
    /// returns the base rules.
    pub fn under<'a>(&self, markers: impl IntoIterator<Item = &'a str>) -> Result<Tech> {
        let mut active: BTreeSet<&str> = BTreeSet::new();
        for name in markers {
            if !self.base.mos_markers.contains_key(name) {
                return Err(Error::Rules(format!(
                    "{} has no MOSFET marker {}",
                    self.name(),
                    quoted(name)
                )));
            }
            active.insert(name);
        }
        if active.is_empty() {
            return Ok(Tech {
                base: Arc::clone(&self.base),
                markers: Vec::new(),
                layers_view: None,
                rules_view: None,
                uncontacted_nm: self.pdk().source_drain.uncontacted_nm,
            });
        }

        let layout = self.layout();
        let active_markers: Vec<&MosMarker> = active
            .iter()
            .map(|name| &layout.mos_markers[self.base.mos_markers[*name]])
            .collect();

        // Layer overrides: largest figure among active markers that set it.
        let mut max_width: HashMap<&str, i64> = HashMap::new();
        let mut max_space: HashMap<&str, i64> = HashMap::new();
        for marker in &active_markers {
            for ml in &marker.layers {
                if ml.min_width_nm > 0 {
                    max_width
                        .entry(ml.name.as_str())
                        .and_modify(|v| *v = (*v).max(ml.min_width_nm))
                        .or_insert(ml.min_width_nm);
                }
                if ml.min_space_nm > 0 {
                    max_space
                        .entry(ml.name.as_str())
                        .and_modify(|v| *v = (*v).max(ml.min_space_nm))
                        .or_insert(ml.min_space_nm);
                }
            }
        }
        let mut layers_view = layout.layers.clone();
        for (name, width) in max_width {
            layers_view[self.base.layers[name]].min_width_nm = width;
        }
        for (name, space) in max_space {
            layers_view[self.base.layers[name]].min_space_nm = space;
        }

        // Pair rule overrides: space_nm is symmetric across unordered pairs;
        // enclosure_nm and extension_nm keep direction.
        let mut space_overrides: HashMap<(&str, &str), i64> = HashMap::new();
        let mut written_space_dirs: Vec<(&str, &str)> = Vec::new();
        let mut enclosure_overrides: HashMap<(&str, &str), i64> = HashMap::new();
        let mut extension_overrides: HashMap<(&str, &str), i64> = HashMap::new();
        for marker in &active_markers {
            for r in &marker.rules {
                if let Some(space) = r.space_nm {
                    let pair = unordered(&r.layer, &r.other);
                    space_overrides
                        .entry(pair)
                        .and_modify(|v| *v = (*v).max(space))
                        .or_insert(space);
                    written_space_dirs.push((r.layer.as_str(), r.other.as_str()));
                }
                if let Some(enclosure) = r.enclosure_nm {
                    enclosure_overrides
                        .entry((r.layer.as_str(), r.other.as_str()))
                        .and_modify(|v| *v = (*v).max(enclosure))
                        .or_insert(enclosure);
                }
                if let Some(extension) = r.extension_nm {
                    extension_overrides
                        .entry((r.layer.as_str(), r.other.as_str()))
                        .and_modify(|v| *v = (*v).max(extension))
                        .or_insert(extension);
                }
            }
        }

        let mut rules_vec = layout.rules.clone();
        let mut rules_idx = self.base.rules.clone();
        let ensure_rule = |rules_vec: &mut Vec<Rule>,
                           rules_idx: &mut HashMap<String, HashMap<String, usize>>,
                           layer: &str,
                           other: &str|
         -> usize {
            if let Some(&i) = rules_idx.get(layer).and_then(|m| m.get(other)) {
                return i;
            }
            let i = rules_vec.len();
            rules_vec.push(Rule {
                layer: layer.to_string(),
                other: other.to_string(),
                ..Default::default()
            });
            rules_idx
                .entry(layer.to_string())
                .or_default()
                .insert(other.to_string(), i);
            i
        };

        // Update every existing base rule whose unordered pair has a space override.
        for r in &mut rules_vec {
            if let Some(&space) = space_overrides.get(&unordered(&r.layer, &r.other)) {
                r.space_nm = Some(space);
            }
        }
        // Also ensure every directed pair explicitly written by an active marker
        // exists with the combined space override.
        for (layer, other) in written_space_dirs {
            let space = space_overrides[&unordered(layer, other)];
            let i = ensure_rule(&mut rules_vec, &mut rules_idx, layer, other);
            rules_vec[i].space_nm = Some(space);
        }
        for ((layer, other), enclosure) in enclosure_overrides {
            let i = ensure_rule(&mut rules_vec, &mut rules_idx, layer, other);
            rules_vec[i].enclosure_nm = Some(enclosure);
        }
        for ((layer, other), extension) in extension_overrides {
            let i = ensure_rule(&mut rules_vec, &mut rules_idx, layer, other);
            rules_vec[i].extension_nm = Some(extension);
        }

        let uncontacted_nm = active_markers
            .iter()
            .filter_map(|m| (m.uncontacted_nm > 0).then_some(m.uncontacted_nm))
            .max()
            .unwrap_or(self.pdk().source_drain.uncontacted_nm);

        Ok(Tech {
            base: Arc::clone(&self.base),
            markers: active.into_iter().map(str::to_string).collect(),
            layers_view: Some(layers_view),
            rules_view: Some(RulesView {
                rules: rules_vec,
                index: rules_idx,
            }),
            uncontacted_nm,
        })
    }

    /// A view of this PDK's layout rules for MOSFET class `device_class`,
    /// under the markers of its `LayoutRules.mos_classes` entry.
    pub fn of_class(&self, device_class: &str) -> Result<Tech> {
        let Some(entry) = self.mos_class_layout(device_class) else {
            return Err(Error::Rules(format!(
                "{}'s layout rules give no layout for device class {}",
                self.name(),
                quoted(device_class)
            )));
        };
        self.under(entry.markers.iter().map(String::as_str))
    }

    /// The least space from MOSFET marker `marker` to shapes on `layer` that
    /// stand outside it:
    ///
    /// - for `layer == marker`, the marker layer's own `min_space_nm`;
    /// - for another MOSFET marker, the `outside` figure if either marker
    ///   specifies the other, else the larger of their two `min_space_nm`
    ///   values;
    /// - for any other layer, the largest `outside` space given for `layer` or
    ///   any layer sharing its GDS layer, or 0 where none applies.
    pub fn marker_space(&self, marker: &str, layer: &str) -> Result<i64> {
        let Some(&marker_i) = self.base.mos_markers.get(marker) else {
            return Err(Error::Rules(format!(
                "{} has no MOSFET marker {}",
                self.name(),
                quoted(marker)
            )));
        };
        if layer == marker {
            return Ok(self.layer(marker)?.min_space_nm);
        }
        let layout = self.layout();
        let marker_def = &layout.mos_markers[marker_i];
        if let Some(&other_i) = self.base.mos_markers.get(layer) {
            if let Some(o) = marker_def.outside.iter().find(|o| o.layer == layer) {
                return Ok(o.space_nm);
            }
            let other_def = &layout.mos_markers[other_i];
            if let Some(o) = other_def.outside.iter().find(|o| o.layer == marker) {
                return Ok(o.space_nm);
            }
            return Ok(self
                .layer(marker)?
                .min_space_nm
                .max(self.layer(layer)?.min_space_nm));
        }
        let found = marker_def
            .outside
            .iter()
            .filter(|o| same_gds_or_name(layout, &self.base.layers, &o.layer, layer))
            .map(|o| o.space_nm)
            .max()
            .unwrap_or(0);
        Ok(found)
    }

    /// The MOSFET marker layers active in this view, sorted by name; empty for
    /// the base rules.
    pub fn markers(&self) -> &[String] {
        &self.markers
    }

    /// The length of a region between two gates that the rows draw without a
    /// contact under this view: the largest positive `MosMarker.uncontacted_nm`
    /// among active markers, else `Pdk.source_drain.uncontacted_nm`.
    pub fn uncontacted_nm(&self) -> i64 {
        self.uncontacted_nm
    }

    /// Whether `layer` is declared in `LayoutRules.mos_markers`.
    pub fn is_mos_marker(&self, layer: &str) -> bool {
        self.base.mos_markers.contains_key(layer)
    }

    /// The `MosMarker` entry for `layer`, if any.
    pub fn mos_marker(&self, layer: &str) -> Option<&MosMarker> {
        self.base
            .mos_markers
            .get(layer)
            .map(|&i| &self.layout().mos_markers[i])
    }

    /// The `MosClassLayout` entry for `device_class`, if any.
    pub fn mos_class_layout(&self, device_class: &str) -> Option<&MosClassLayout> {
        self.base
            .mos_classes
            .get(device_class)
            .map(|&i| &self.layout().mos_classes[i])
    }

    /// Whether the rows draw MOSFETs of `device_class`: the single predicate
    /// shared by the rows' refusal and the rules ledger
    /// ([`draws_mos_class_entry`]).
    pub fn draws_mos_class(&self, device_class: &str) -> bool {
        self.mos_class_layout(device_class)
            .is_some_and(draws_mos_class_entry)
    }

    /// The MOSFET classes that the rows draw, in descriptor order.
    pub fn drawable_mos_classes(&self) -> Vec<&str> {
        self.layout()
            .mos_classes
            .iter()
            .filter(|entry| self.draws_mos_class(&entry.device_class))
            .map(|entry| entry.device_class.as_str())
            .collect()
    }

    /// The descriptor's one MOSFET class whose layout entry names no marker,
    /// if any. Stored rows and frames omit this class name and resolve it from
    /// this entry where a MOSFET class is needed.
    pub fn base_mos_class(&self) -> Option<&str> {
        self.layout()
            .mos_classes
            .iter()
            .find(|entry| entry.markers.is_empty())
            .map(|entry| entry.device_class.as_str())
    }

    /// All MOSFET markers declared in `LayoutRules.mos_markers`.
    pub fn mos_markers(&self) -> &[MosMarker] {
        &self.layout().mos_markers
    }

    /// The base rules of this PDK, with no markers active.
    pub fn base(&self) -> Tech {
        Tech {
            base: Arc::clone(&self.base),
            markers: Vec::new(),
            layers_view: None,
            rules_view: None,
            uncontacted_nm: self.pdk().source_drain.uncontacted_nm,
        }
    }

    /// The MOSFET class whose `LayoutRules.mos_classes` entry has exactly
    /// `markers`, if any (the empty set matches the marker-free class entry).
    pub fn mos_class_for_markers(&self, markers: &BTreeSet<&str>) -> Option<&str> {
        self.layout()
            .mos_classes
            .iter()
            .find(|entry| {
                entry.markers.len() == markers.len()
                    && entry.markers.iter().all(|m| markers.contains(m.as_str()))
            })
            .map(|entry| entry.device_class.as_str())
    }

    /// Whether two MOSFET marker layers may stand over the same run: either
    /// they are the same layer, or some `LayoutRules.mos_classes` entry names
    /// both.
    pub fn markers_compatible(&self, a: &str, b: &str) -> bool {
        a == b
            || self.layout().mos_classes.iter().any(|entry| {
                entry.markers.iter().any(|m| m == a) && entry.markers.iter().any(|m| m == b)
            })
    }

    /// Whether MOSFET marker `marker` either gives an outside space to `layer`
    /// or changes a figure touching `layer` (matching GDS aliases).
    pub fn marker_affects_layer(&self, marker: &str, layer: &str) -> Result<bool> {
        if self.marker_space(marker, layer)? > 0 {
            return Ok(true);
        }
        let marker_i = self.base.mos_markers[marker];
        let layout = self.layout();
        let def = &layout.mos_markers[marker_i];
        if def.layers.iter().any(|ml| {
            (ml.min_width_nm > 0 || ml.min_space_nm > 0)
                && same_gds_or_name(layout, &self.base.layers, &ml.name, layer)
        }) {
            return Ok(true);
        }
        Ok(def.rules.iter().any(|r| {
            same_gds_or_name(layout, &self.base.layers, &r.layer, layer)
                || same_gds_or_name(layout, &self.base.layers, &r.other, layer)
        }))
    }

    /// The descriptor that the rules read.
    pub fn pdk(&self) -> &Pdk {
        &self.base.pdk
    }

    pub fn name(&self) -> &str {
        &self.base.pdk.name
    }

    fn layout(&self) -> &LayoutRules {
        &self.base.pdk.layout
    }

    fn rules_error(&self, what: String) -> Error {
        Error::Rules(format!(
            "{}'s layout rules don't give the {what}",
            self.name()
        ))
    }

    /// The manufacturing grid, in nm.
    pub fn grid(&self) -> i64 {
        self.base.pdk.grid_nm
    }

    /// `value` rounded up to the grid.
    pub fn snap_up(&self, value: i64) -> Result<i64> {
        let negated = value.checked_neg().ok_or(Error::Overflow)?;
        let steps = floor_div(negated, self.grid())?;
        times(-steps, self.grid())
    }

    /// `value` rounded down to the grid.
    pub fn snap_down(&self, value: i64) -> Result<i64> {
        times(floor_div(value, self.grid())?, self.grid())
    }

    pub fn has(&self, layer: &str) -> bool {
        self.base.layers.contains_key(layer)
    }

    /// The index of layer `name` in the descriptor's `layers`.
    pub fn layer_index(&self, name: &str) -> Result<usize> {
        self.base
            .layers
            .get(name)
            .copied()
            .ok_or_else(|| Error::Rules(format!("{} has no layer {}", self.name(), quoted(name))))
    }

    pub fn layer(&self, name: &str) -> Result<&Layer> {
        let index = self.layer_index(name)?;
        Ok(match &self.layers_view {
            Some(layers) => &layers[index],
            None => &self.layout().layers[index],
        })
    }

    /// The minimum width of `layer`'s shapes.
    pub fn width(&self, layer: &str) -> Result<i64> {
        self.required(self.layer(layer)?.min_width_nm, || format!("{layer} width"))
    }

    /// Whether `layer` is one of the descriptor's `metals`.
    pub fn is_metal(&self, layer: &str) -> bool {
        self.layout().metals.iter().any(|metal| metal == layer)
    }

    /// How the sign-off decks hold a stub of `layer`'s wide metal
    /// (`Layer.wide_stubs`); `WideStubs::Region` for a layer that isn't a
    /// metal or has no wide-metal rule, and for a value that this build
    /// doesn't know.
    pub fn wide_stubs(&self, layer: &str) -> Result<WideStubs> {
        if !self.is_metal(layer) {
            return Ok(WideStubs::Region);
        }
        let rules = self.layer(layer)?;
        if rules.wide_width_nm <= 0 || rules.wide_space_nm <= 0 {
            return Ok(WideStubs::Region);
        }
        Ok(match rules.wide_stubs.as_known() {
            Some(layer::WideStubs::HALO) => WideStubs::Halo,
            Some(layer::WideStubs::WHOLE) => WideStubs::Whole,
            _ => WideStubs::Region,
        })
    }

    /// The width that G13 draws a least-width line of metal `layer` at: its
    /// least width increased by the descriptor's
    /// `relaxed_line_width_percent` of it, the increase rounded up to the
    /// grid. None for a layer that isn't a metal, or on a PDK whose
    /// descriptor gives no such figure.
    pub fn relaxed_width(&self, layer: &str) -> Result<Option<i64>> {
        let Some(percent) = self.layout().relaxed_line_width_percent else {
            return Ok(None);
        };
        if !self.is_metal(layer) {
            return Ok(None);
        }
        let least = self.width(layer)?;
        Ok(Some(plus(least, self.increase(least, percent)?)?))
    }

    /// The end cap that G13 draws a gate's poly at past the diffusion, at a
    /// finger's free end: the least (`extension` of poly past diffusion)
    /// increased by the descriptor's `relaxed_end_cap_percent` of it, the
    /// increase rounded up to the grid. None on a PDK whose descriptor
    /// gives no such figure.
    pub fn relaxed_end_cap(&self) -> Result<Option<i64>> {
        let Some(percent) = self.layout().relaxed_end_cap_percent else {
            return Ok(None);
        };
        let least = self.extension("poly", "diff")?;
        Ok(Some(plus(least, self.increase(least, percent)?)?))
    }

    /// The enclosure of `cut` by metal `layer` that G13 draws: each of the
    /// least enclosure's figures, on the sides and at the ends, increased
    /// by the descriptor's `relaxed_enclosure_percent` of it, the increase
    /// rounded up to the grid. None for a layer that isn't a metal, or on a
    /// PDK whose descriptor gives no such figure.
    pub fn relaxed_enclosure(&self, layer: &str, cut: &str) -> Result<Option<Enclosure>> {
        let Some(percent) = self.layout().relaxed_enclosure_percent else {
            return Ok(None);
        };
        if !self.is_metal(layer) {
            return Ok(None);
        }
        let least = self.enclosure(layer, cut)?;
        Ok(Some(Enclosure {
            sides: plus(least.sides, self.increase(least.sides, percent)?)?,
            ends: plus(least.ends, self.increase(least.ends, percent)?)?,
        }))
    }

    /// `percent` of `least`, rounded up to a whole nm and then to the grid.
    fn increase(&self, least: i64, percent: i32) -> Result<i64> {
        let hundredths = times(least, i64::from(percent))?;
        self.snap_up(floor_div(plus(hundredths, 99)?, 100)?)
    }

    /// `least` increased by `percent` of it, the increase rounded up to the
    /// grid; None where the descriptor doesn't give `percent`.
    fn relaxed(&self, least: i64, percent: Option<i32>) -> Result<Option<i64>> {
        percent
            .map(|percent| plus(least, self.increase(least, percent)?))
            .transpose()
    }

    /// Ledare's drawn space, beyond the PDK's least (`space`), which stays
    /// the PDK's: between two nets' shapes of a metal `layer`, by the
    /// descriptor's `relaxed_space_percent` (GF180MCU's 5.3 item 2 and
    /// DFM.2), and between poly and diffusion or a tap, by
    /// `relaxed_poly_to_diffusion_percent` (DFM.7 and DFM.8), unless the
    /// layout keeps it at the least (`least`). None for other layers, or on
    /// a PDK whose descriptor gives no such figure.
    pub fn relaxed_space(
        &self,
        layer: &str,
        other: Option<&str>,
        least: LeastRows,
    ) -> Result<Option<i64>> {
        let other = match other {
            Some(other) if other != layer => other,
            _ => {
                if !self.is_metal(layer) {
                    return Ok(None);
                }
                let space = self.space(layer, None)?;
                return self.relaxed(space, self.layout().relaxed_space_percent);
            }
        };
        let pair = [layer, other];
        let diffusion = pair.iter().any(|l| *l == "diff" || *l == "tap");
        if pair.contains(&"poly") && diffusion {
            if least.poly {
                return Ok(None);
            }
            let space = self.space(layer, Some(other))?;
            return self.relaxed(space, self.layout().relaxed_poly_to_diffusion_percent);
        }
        Ok(None)
    }

    /// The space at which the layout places shapes of `layer`, or of
    /// `layer` and `other`, where a block states no `allow_min_space`: the
    /// relaxed space where the PDK gives the figure (`relaxed_space`), else
    /// the least (`space`).
    pub fn drawn_space(&self, layer: &str, other: Option<&str>, least: LeastRows) -> Result<i64> {
        match self.relaxed_space(layer, other, least)? {
            Some(relaxed) => Ok(relaxed),
            None => self.space(layer, other),
        }
    }

    /// A wider gate's end region, `end` long at the least, where a row
    /// steps to narrower neighbours, lengthened by the descriptor's
    /// `relaxed_step_percent` (GF180MCU's DFM.11), unless the layout keeps
    /// it at the least (`least`); `end` where it's unset.
    pub fn relaxed_step_end(&self, end: i64, least: LeastRows) -> Result<i64> {
        if least.diff {
            return Ok(end);
        }
        Ok(self
            .relaxed(end, self.layout().relaxed_step_percent)?
            .unwrap_or(end))
    }

    /// The minimum space between shapes of `layer`, or between `layer`'s
    /// and `other`'s.
    pub fn space(&self, layer: &str, other: Option<&str>) -> Result<i64> {
        match other {
            Some(other) if other != layer => self.field(
                layer,
                other,
                |rule| rule.space_nm,
                || format!("space from {layer} to {other}"),
            ),
            _ => self.required(self.layer(layer)?.min_space_nm, || format!("{layer} space")),
        }
    }

    /// The space that a rule gives from `layer`'s shapes to `other`'s, a
    /// layer of its own; None where none does, which `space` makes an
    /// error, without the error's words, which the spacing would drop.
    pub fn rule_space(&self, layer: &str, other: &str) -> Option<i64> {
        self.rule(layer, other).and_then(|rule| rule.space_nm)
    }

    /// The space that other shapes of `layer` keep from one at least
    /// `width` wide both ways, if that makes it wide metal, which needs more
    /// than `space`; 0 otherwise.
    pub fn wide_space(&self, layer: &str, width: i64) -> Result<i64> {
        let rule = self.layer(layer)?;
        if rule.wide_width_nm != 0 && width >= rule.wide_width_nm {
            return Ok(rule.wide_space_nm);
        }
        Ok(0)
    }

    /// The minimum area of `layer`'s shapes, in nm^2; 0 if none.
    pub fn area(&self, layer: &str) -> Result<i64> {
        Ok(self.layer(layer)?.min_area_nm2)
    }

    /// How far `layer` must enclose `other`.
    pub fn enclosure(&self, layer: &str, other: &str) -> Result<Enclosure> {
        let sides = self.field(
            layer,
            other,
            |rule| rule.enclosure_nm,
            || format!("enclosure of {other} by {layer}"),
        )?;
        let ends = self.rule(layer, other).and_then(|r| r.end_enclosure_nm);
        Ok(Enclosure {
            sides,
            ends: sides.max(ends.unwrap_or(0)),
        })
    }

    /// How far `layer` must extend past the edges of `other` it crosses.
    pub fn extension(&self, layer: &str, other: &str) -> Result<i64> {
        self.field(
            layer,
            other,
            |rule| rule.extension_nm,
            || format!("extension of {layer} past {other}"),
        )
    }

    /// The index of cut layer `name` in the descriptor's `cuts`.
    pub fn cut_index(&self, name: &str) -> Result<usize> {
        self.base.cuts.get(name).copied().ok_or_else(|| {
            Error::Rules(format!("{} has no cut layer {}", self.name(), quoted(name)))
        })
    }

    pub fn cut(&self, name: &str) -> Result<&Cut> {
        Ok(&self.layout().cuts[self.cut_index(name)?])
    }

    /// The index of the cut that joins conductor `below` to `above`.
    pub fn cut_between(&self, below: &str, above: &str) -> Result<usize> {
        self.layout()
            .cuts
            .iter()
            .position(|cut| cut.below.iter().any(|b| b == below) && cut.above == above)
            .ok_or_else(|| {
                Error::Rules(format!(
                    "{} has no cut from {below} to {above}",
                    self.name()
                ))
            })
    }

    /// The conductors that cuts join, bottom up, from the lowest ("li" on
    /// sky130A, "m1" on gf180mcuD): each layer that a cut joins from above,
    /// and each metal (`LayoutRules.metals`) that one joins from below, as
    /// `m1` is where no cut reaches it from below it, in the chain that the
    /// cuts make of them, each joined to the next one up. Not diffusion,
    /// taps or poly, nor a MIM capacitor's top plate or a resistor's head,
    /// which only a cut's `below` names, which are no metals and which their
    /// devices draw (`wires` adds the plate). `Tech::new` refuses a
    /// descriptor whose cuts join from below any other layer, join a layer
    /// from below by two cuts, leave a metal unjoined or make no such
    /// chain, or whose metals aren't conductors one after another
    /// (`conductors_of`).
    pub fn conductors(&self) -> Vec<&str> {
        self.base.conductors.iter().map(String::as_str).collect()
    }

    /// The indices of the cuts from conductor `bottom` up to `top`, in
    /// order; `bottom` may also be diffusion, a tap or poly.
    pub fn stack(&self, bottom: &str, top: &str) -> Result<Vec<usize>> {
        let cuts = &self.layout().cuts;
        let mut found = Vec::new();
        let mut layer = bottom;
        while layer != top {
            let Some(index) = cuts.iter().position(|c| c.below.iter().any(|b| b == layer)) else {
                return Err(Error::Rules(format!(
                    "{} has no way from {bottom} up to {top}",
                    self.name()
                )));
            };
            found.push(index);
            layer = &cuts[index].above;
        }
        Ok(found)
    }

    /// The conductors that `cut` joins.
    pub fn connects(&self, cut: &str) -> Result<Vec<&str>> {
        let cut = self.cut(cut)?;
        Ok(cut
            .below
            .iter()
            .chain([&cut.above])
            .map(String::as_str)
            .collect())
    }

    /// The conductors on which the PDK's end-pad guideline asks for a pad
    /// wider than a narrow line at `cut`'s end (`Cut.end_pad_layers` in
    /// pdk.proto): none on a PDK without one.
    pub fn end_pad_layers(&self, cut: &str) -> Result<&[String]> {
        Ok(&self.cut(cut)?.end_pad_layers)
    }

    /// How far the pad that the PDK's end-pad guideline asks for at `cut`'s
    /// end of a narrow line of `layer` reaches past the line's sides, and
    /// past the cut along the line: the cut's end enclosure by `layer`,
    /// which G13 draws (the crate `relaxed_fill`'s `end_pad_candidates`) and the
    /// lowering keeps room for (decisions/routing.md, "The
    /// lowering keeps the room of the end pad ..."). None where the
    /// guideline asks for no pad on `layer` at `cut` (`end_pad_layers`).
    pub fn end_pad_reach(&self, layer: &str, cut: &str) -> Result<Option<i64>> {
        if !self.end_pad_layers(cut)?.iter().any(|l| l == layer) {
            return Ok(None);
        }
        Ok(Some(self.enclosure(layer, cut)?.ends))
    }

    /// How far the lowering's room of an end pad on `layer` reaches past the
    /// pad on every side (decisions/routing.md, "The lowering keeps
    /// the room of the end pad ..."): as far as G13's width pass widens each
    /// edge of another net's least-wide line of `layer` toward the pad, as it
    /// gives a line's free edges equal shares, half the relaxed width's
    /// increase (`relaxed_width`) rounded up to the grid; 0 where the PDK
    /// gives no relaxed width. A cell's box, beyond which no line widens,
    /// holds the room less this.
    pub fn end_room_growth(&self, layer: &str) -> Result<i64> {
        let least = self.width(layer)?;
        let Some(relaxed) = self.relaxed_width(layer)? else {
            return Ok(0);
        };
        let grid = self.grid();
        let half = (relaxed - least + 1).div_euclid(2);
        Ok(-(-half).div_euclid(grid) * grid)
    }

    pub fn is_cut(&self, layer: &str) -> bool {
        self.base.cuts.contains_key(layer)
    }

    /// Whether shapes on `layer` carry nets (cuts excluded).
    pub fn is_conductor(&self, layer: &str) -> bool {
        self.base.conducting.contains(layer)
    }

    /// Every layer that carries nets: those that cuts join.
    pub fn conducting(&self) -> impl Iterator<Item = &str> {
        self.base.conducting.iter().map(String::as_str)
    }

    /// The conductors that the electromigration check's network makes
    /// wires of, which carry current along them: every conductor
    /// (`conductors`), bottom up, then the other layers that a cut joins
    /// from below but diffusion, taps and poly (`NODE_LAYERS`), which are no
    /// conductors, such as the top plate of MIM capacitors.
    pub fn wires(&self) -> Vec<&str> {
        let mut found: Vec<&str> = self
            .conductors()
            .into_iter()
            .filter(|layer| !NODE_LAYERS.contains(layer))
            .collect();
        for cut in &self.layout().cuts {
            for layer in &cut.below {
                if !NODE_LAYERS.contains(&layer.as_str()) && !found.contains(&layer.as_str()) {
                    found.push(layer);
                }
            }
        }
        found
    }

    /// How far any point of a transistor's diffusion, of `device_class`,
    /// may be from the contacts of the nearest tap of its well or of the
    /// substrate, so that it can't latch up, in nm: the least that the
    /// class's rules allow (`HazardAnswers.tap_distance`), each rule the distance
    /// of its last step at or below the least space from an n-well to
    /// n-type diffusion outside n-wells within the rule's reach of the
    /// diffusion (`TapRule.well_space_within_nm`), which `well_space`
    /// gives, in nm, for a reach in nm (infinite where there is none;
    /// ledare/layout/rows/taps/taps.py measures it). A rule of one step asks
    /// no space. An error where the descriptor gives no figure, as the rows
    /// draw their taps by it: where it leaves the hazard unanswered,
    /// answers it by a deck or as unchecked, or gives the class no rule;
    /// and where a rule's steps don't start at a space of 0, or a rule of
    /// several steps gives no reach.
    pub fn tap_distance<E>(
        &self,
        device_class: &str,
        well_space: &mut dyn FnMut(i64) -> std::result::Result<f64, E>,
    ) -> std::result::Result<i64, TapError<E>> {
        let mut measured = |within: i64| well_space(within).map(Space::Float);
        self.distance_at(device_class, &mut measured)
    }

    /// `tap_distance`, at well spaces that are a float or, where
    /// `tap_limits` widens one to a step's, that step's whole nm.
    fn distance_at<E>(
        &self,
        device_class: &str,
        well_space: &mut dyn FnMut(i64) -> std::result::Result<Space, E>,
    ) -> std::result::Result<i64, TapError<E>> {
        let hazard = &self.base.pdk.signoff.tap_distance;
        let (kind, empty) = match &hazard.answer {
            None => (None, false),
            Some(tap_distance::Answer::Limits(limits)) => (Some("limits"), limits.rules.is_empty()),
            Some(tap_distance::Answer::Deck(_)) => (Some("deck"), false),
            Some(tap_distance::Answer::Unchecked(_)) => (Some("unchecked"), false),
        };
        figures::required(self.name(), "tap_distance", kind, empty).map_err(Error::Rules)?;
        let Some(tap_distance::Answer::Limits(limits)) = &hazard.answer else {
            unreachable!("figures are required")
        };
        let rules: Vec<_> = limits
            .rules
            .iter()
            .filter(|rule| rule.device_class == device_class && !rule.steps.is_empty())
            .collect();
        let name = self.name();
        if rules.is_empty() {
            return Err(Error::Rules(format!(
                "{name}'s descriptor gives no tap distance of {device_class} devices"
            ))
            .into());
        }
        let mut distances = Vec::with_capacity(rules.len());
        for rule in rules {
            if rule.steps[0].well_space_nm != 0 {
                return Err(Error::Rules(format!(
                    "{name}'s descriptor gives {device_class} devices a tap distance whose \
                     steps don't start at a well space of 0"
                ))
                .into());
            }
            if rule.steps.len() == 1 {
                distances.push(rule.steps[0].distance_nm);
                continue;
            }
            if rule.well_space_within_nm <= 0 {
                return Err(Error::Rules(format!(
                    "{name}'s descriptor gives {device_class} devices a tap distance of \
                     several steps without the reach of the space that they step by \
                     (well_space_within_nm)"
                ))
                .into());
            }
            // A rule's steps are from the least well space up, as
            // tech_test.py's DescriptorTest requires.
            let space = well_space(rule.well_space_within_nm).map_err(TapError::WellSpace)?;
            let last = rule
                .steps
                .iter()
                .rev()
                .find(|s| space.holds(s.well_space_nm))
                .ok_or(Error::NoStep)?;
            distances.push(last.distance_nm);
        }
        Ok(distances.into_iter().min().expect("a rule at least"))
    }

    /// What the class's rules allow (`tap_distance`) at the spaces from an
    /// n-well that `well_space` gives, by reach, and at each wider space at
    /// which a rule of several steps allows more: each distance with the
    /// spaces that it needs beyond those, as (reach, space) pairs, none for
    /// the first, from the least distance up, but those whose spaces cover
    /// another's that allows as much. As a wider space never allows less
    /// (tech_test.py's `DescriptorTest`), each distance holds wherever its
    /// spaces do (decisions/rows.md, "As a lowering spreads the rows,
    /// ..."). `well_space` is called as Python's did, in its order.
    pub fn tap_limits<E>(
        &self,
        device_class: &str,
        well_space: &mut dyn FnMut(i64) -> std::result::Result<f64, E>,
    ) -> std::result::Result<Vec<TapLimit>, TapError<E>> {
        let base = self.tap_distance(device_class, well_space)?;
        // Each rule's ways: at its step already, or at each wider space at
        // which one of its steps starts, by its reach.
        let mut ways: Vec<Vec<Option<(i64, i64)>>> = Vec::new();
        let rules = match &self.base.pdk.signoff.tap_distance.answer {
            Some(tap_distance::Answer::Limits(limits)) => limits.rules.as_slice(),
            _ => &[],
        };
        for rule in rules {
            if rule.device_class != device_class || rule.steps.len() < 2 {
                continue;
            }
            let within = rule.well_space_within_nm;
            let space = well_space(within).map_err(TapError::WellSpace)?;
            let mut way = vec![None];
            way.extend(
                rule.steps
                    .iter()
                    .filter(|s| above(s.well_space_nm, space))
                    .map(|s| Some((within, s.well_space_nm))),
            );
            ways.push(way);
        }
        // What each combination of the ways needs, in the order of
        // Python's itertools.product, the last way's step the fastest.
        let mut found: Vec<(Vec<(i64, i64)>, i64)> = vec![(Vec::new(), base)];
        let mut at = vec![0usize; ways.len()];
        if ways.iter().all(|way| !way.is_empty()) {
            loop {
                let needs = needs(ways.iter().zip(&at).map(|(way, &i)| way[i]));
                if !found.iter().any(|(other, _)| *other == needs) {
                    let least: BTreeMap<i64, i64> = needs.iter().copied().collect();
                    let mut wider = |within: i64| -> std::result::Result<Space, E> {
                        let space = well_space(within)?;
                        let least = least.get(&within).copied().unwrap_or(0);
                        // Python's max(space, least): the first unless the
                        // second is more, kept a whole nm, not a float.
                        Ok(if above(least, space) {
                            Space::Whole(least)
                        } else {
                            Space::Float(space)
                        })
                    };
                    let allowed = self.distance_at(device_class, &mut wider)?;
                    found.push((needs, allowed));
                }
                // The next combination, or the end.
                let mut way = ways.len();
                loop {
                    if way == 0 {
                        break;
                    }
                    way -= 1;
                    at[way] += 1;
                    if at[way] < ways[way].len() {
                        break;
                    }
                    at[way] = 0;
                }
                if at.iter().all(|&i| i == 0) {
                    break;
                }
            }
        }
        let mut limits: Vec<TapLimit> = found
            .iter()
            .filter(|(needs, allowed)| {
                !found
                    .iter()
                    .any(|(other, more)| other != needs && more >= allowed && covers(needs, other))
            })
            .map(|(needs, allowed)| (*allowed, needs.clone()))
            .collect();
        limits.sort();
        Ok(limits)
    }

    /// Whether the descriptor gives figures for the metal around a matched
    /// device's cuts (`HazardAnswers.matched_cuts`), by which the rows and the
    /// resistors draw them, rather than answering the hazard as unchecked.
    /// An error as `matched_enclosure` gives.
    pub fn holds_matched_cuts(&self) -> Result<bool> {
        self.matched_enclosure("", "")?;
        Ok(matches!(
            self.base.pdk.signoff.matched_cuts.answer,
            Some(matched_cuts::Answer::Limits(_))
        ))
    }

    /// How far `layer` must enclose `cut` on every side over a matched
    /// device's cuts, in nm, by the descriptor's answer to the matched cuts
    /// (`HazardAnswers.matched_cuts`), by which the rows and the resistors draw
    /// them: its figure for the pair, or 0 where it gives none, or answers
    /// the hazard as unchecked, so that the rows draw the layer's own
    /// enclosure (`enclosure`). An error where it leaves the hazard
    /// unanswered, or answers it by a deck, which gives the rows no figure.
    pub fn matched_enclosure(&self, layer: &str, cut: &str) -> Result<i64> {
        let limits = match &self.base.pdk.signoff.matched_cuts.answer {
            None | Some(matched_cuts::Answer::Deck(_)) => {
                let how = if self.base.pdk.signoff.matched_cuts.answer.is_none() {
                    "doesn't answer"
                } else {
                    "answers by a deck"
                };
                return Err(Error::Rules(format!(
                    "{}'s descriptor {how} the matched cuts (signoff.matched_cuts), by whose \
                     figures the rows draw the metal around a matched device's cuts: give \
                     them, or answer it as unchecked",
                    self.name()
                )));
            }
            Some(matched_cuts::Answer::Unchecked(_)) => return Ok(0),
            Some(matched_cuts::Answer::Limits(limits)) => limits,
        };
        figures::required(
            self.name(),
            "matched_cuts",
            Some("limits"),
            limits.enclosures.is_empty(),
        )
        .map_err(Error::Rules)?;
        Ok(limits
            .enclosures
            .iter()
            .filter(|e| e.cut == cut && e.layer == layer)
            .map(|e| e.enclosure_nm)
            .max()
            .unwrap_or(0))
    }

    /// Whether the descriptor gives electromigration limits: where it
    /// answers the hazard by a deck or as unchecked, it gives none.
    pub fn current_limits(&self) -> bool {
        !self.base.electromigration.columns.is_empty()
    }

    /// The wires and cuts that no source limits, which the electromigration
    /// check reports as unchecked.
    pub fn unlimited(&self) -> &[String] {
        &self.base.electromigration.unlimited
    }

    /// The index of the limits, in the descriptor's `columns`, that hold at
    /// a junction temperature of `temperature_c`: the column of the
    /// coolest temperature that the descriptor tabulates at or above it, as
    /// every limit falls with temperature. An error if the descriptor gives
    /// no limits, or none at so hot a junction: a limit is never
    /// extrapolated.
    pub fn limit_column(&self, temperature_c: f64) -> Result<usize> {
        let celsius = |i: usize| self.base.celsius[i];
        // Coolest first, in a stable order, as Python's sorted.
        let mut order: Vec<usize> = (0..self.base.celsius.len()).collect();
        order.sort_by(|&a, &b| {
            celsius(a)
                .partial_cmp(&celsius(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        if order.is_empty() {
            return Err(Error::Rules(format!(
                "{}'s descriptor gives no electromigration limits",
                self.name()
            )));
        }
        if let Some(&found) = order.iter().find(|&&i| celsius(i) >= temperature_c) {
            return Ok(found);
        }
        let tabulated: Vec<String> = order.iter().map(|&i| format_g(celsius(i))).collect();
        Err(Error::Rules(format!(
            "no source covers {} at {} °C: its electromigration limits are tabulated at \
             {} °C, and a limit is never extrapolated",
            self.name(),
            format_g(temperature_c),
            tabulated.join(", ")
        )))
    }

    /// The most average current, in mA, of a wire on `layer`, per um of
    /// its drawn width, or of a cut on cut layer `layer`, per cut, on
    /// `below` for a contact (GF180MCU's POLY2 contact has its own), at a
    /// junction temperature of `temperature_c` (`limit_column`): the
    /// unidirectional figure, of a steady current or one always pulsed in
    /// the same direction, which every source gives.
    pub fn current_limit(&self, layer: &str, temperature_c: f64, below: &str) -> Result<f64> {
        let limit = self.limit(layer, temperature_c, below)?;
        self.current(limit.unidirectional.as_option(), layer, "unidirectional")
    }

    /// The unit in which `layer`'s current limits are read: per cut of a
    /// cut layer, else per um of a wire's width.
    fn current_unit(&self, layer: &str) -> &'static str {
        if self.base.cuts.contains_key(layer) {
            PER_CUT
        } else {
            PER_WIDTH
        }
    }

    /// A figure of `layer`'s limits, `name`, in mA per um or per cut, by the
    /// layer's kind (`current_unit`); 0 where the descriptor gives none.
    fn current(&self, figure: Option<&Quantity>, layer: &str, name: &str) -> Result<f64> {
        let Some(figure) = figure else {
            return Ok(0.0);
        };
        let unit = self.current_unit(layer);
        read(self.name(), figure, unit, || {
            format!("{layer}'s {name} limit, in {unit}")
        })
    }

    /// Whether the descriptor gives `layer`, on `below`, a `figure` of a
    /// current that reverses at `temperature_c`: bidirectional, the average
    /// over the direction with the higher peak (GF180MCU's), or RMS
    /// (SKY130's metals').
    pub fn gives(
        &self,
        layer: &str,
        temperature_c: f64,
        figure: Reversing,
        below: &str,
    ) -> Result<bool> {
        let limit = self.limit(layer, temperature_c, below)?;
        Ok(self.current(figure.of(limit), layer, figure.name())? > 0.0)
    }

    /// The `figure` of a current that reverses on `layer`, on `below`, at
    /// `temperature_c`, in mA per um or per cut. An error where the
    /// descriptor gives none (0, as sky130A's bidirectional figures are),
    /// so that a missing figure can't pass for a limit (`gives`).
    pub fn reversing_limit(
        &self,
        layer: &str,
        temperature_c: f64,
        figure: Reversing,
        below: &str,
    ) -> Result<f64> {
        let limit = self.limit(layer, temperature_c, below)?;
        let value = self.current(figure.of(limit), layer, figure.name())?;
        // Not more than 0, nor a number: no figure.
        if value.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            let index = self.limit_column(temperature_c)?;
            let on = if below.is_empty() {
                String::new()
            } else {
                format!(" on {below}")
            };
            return Err(Error::Rules(format!(
                "{}'s electromigration limits at {} °C give no {} figure of {layer}{on}",
                self.name(),
                format_g(self.base.celsius[index]),
                figure.name()
            )));
        }
        Ok(value)
    }

    /// The descriptor's entry of `layer`'s limits, on `below`, at
    /// `temperature_c`.
    fn limit(&self, layer: &str, temperature_c: f64, below: &str) -> Result<&CurrentLimit> {
        let index = self.limit_column(temperature_c)?;
        let column = &self.base.electromigration.columns[index];
        if self.unlimited().iter().any(|l| l == layer) {
            return Err(Error::Rules(format!(
                "{} limits no current of {layer}: it is unlimited",
                self.name()
            )));
        }
        let entries = column.limits.iter().filter(|limit| limit.layer == layer);
        entry(entries, |limit| [&limit.below, ""], below, "").ok_or_else(|| {
            let on = if below.is_empty() {
                String::new()
            } else {
                format!(" on {below}")
            };
            Error::Rules(format!(
                "{}'s electromigration limits at {} °C give no one limit of {layer}{on}",
                self.name(),
                format_g(self.base.celsius[index])
            ))
        })
    }

    /// The resistance of a conductor on `layer` per square, or of a cut on
    /// cut layer `layer` per cut, in ohms, at `corner` of the extraction:
    /// for a contact, on `below` ("diff", "tap" or "poly"), and on
    /// diffusion or a tap, through `implant` ("nplus" or "pplus").
    pub fn resistance(
        &self,
        layer: &str,
        corner: Resistances,
        below: &str,
        implant: &str,
    ) -> Result<f64> {
        let entries = self
            .base
            .electromigration
            .resistances
            .iter()
            .filter(|entry| entry.layer == layer);
        let found = entry(entries, |e| [&e.below, &e.implant], below, implant);
        let Some(found) = found else {
            let mut on = String::new();
            if !below.is_empty() {
                on += &format!(" on {below}");
            }
            if !implant.is_empty() {
                on += &format!(" through {implant}");
            }
            return Err(Error::Rules(format!(
                "{}'s descriptor gives no one resistance of {layer}{on}",
                self.name()
            )));
        };
        read(self.name(), corner.of(found), "ohm", || {
            format!("{layer}'s {} resistance, in ohms", corner.name())
        })
    }

    fn rule(&self, layer: &str, other: &str) -> Option<&Rule> {
        match &self.rules_view {
            Some(view) => Some(&view.rules[*view.index.get(layer)?.get(other)?]),
            None => {
                let i = self.base.rules.get(layer)?.get(other)?;
                Some(&self.layout().rules[*i])
            }
        }
    }

    fn field(
        &self,
        layer: &str,
        other: &str,
        field: impl Fn(&Rule) -> Option<i64>,
        what: impl FnOnce() -> String,
    ) -> Result<i64> {
        self.rule(layer, other)
            .and_then(field)
            .ok_or_else(|| self.rules_error(what()))
    }

    /// `value`, where it is more than 0; else an error that names `what`.
    fn required(&self, value: i64, what: impl FnOnce() -> String) -> Result<i64> {
        if value <= 0 {
            return Err(self.rules_error(what()));
        }
        Ok(value)
    }
}

/// `a` divided by `b`, rounded down, as Python's `//` of integers.
fn floor_div(a: i64, b: i64) -> Result<i64> {
    if b == 0 {
        return Err(Error::NoGrid);
    }
    let quotient = a.checked_div(b).ok_or(Error::Overflow)?;
    Ok(if (a % b != 0) && ((a < 0) != (b < 0)) {
        quotient - 1
    } else {
        quotient
    })
}

fn plus(a: i64, b: i64) -> Result<i64> {
    a.checked_add(b).ok_or(Error::Overflow)
}

fn times(a: i64, b: i64) -> Result<i64> {
    a.checked_mul(b).ok_or(Error::Overflow)
}

/// A well space, as Python held it: the float that the caller measured,
/// or a step's whole nm, which a float may not hold exactly.
#[derive(Clone, Copy)]
enum Space {
    Float(f64),
    Whole(i64),
}

impl Space {
    /// Whether a step at the whole `length` holds at this space: whether
    /// `length` is at most it, exactly.
    fn holds(self, length: i64) -> bool {
        match self {
            Space::Float(value) => at_most(length, value),
            Space::Whole(value) => length <= value,
        }
    }
}

/// Whether the whole `length` is at most `value`, exactly, as Python
/// compares an int with a float: never where `value` is not a number.
fn at_most(length: i64, value: f64) -> bool {
    if value.is_nan() {
        return false;
    }
    // Every whole number at most `value` is at most its floor, which is a
    // whole number in i64's range, or beyond it either way.
    let floor = value.floor();
    if floor >= 9_223_372_036_854_775_808.0 {
        return true;
    }
    if floor < -9_223_372_036_854_775_808.0 {
        return false;
    }
    length <= floor as i64
}

/// Whether the whole `length` is more than `value`, exactly: never where
/// `value` is not a number.
fn above(length: i64, value: f64) -> bool {
    !value.is_nan() && !at_most(length, value)
}

/// The spaces that a combination of rules' steps needs, each rule's space
/// by its reach, or none for a rule at its step already: by reach, the
/// widest that any rule of that reach needs, in the order of the reaches.
fn needs(combination: impl Iterator<Item = Option<(i64, i64)>>) -> Vec<(i64, i64)> {
    let mut widest: BTreeMap<i64, i64> = BTreeMap::new();
    for (within, space) in combination.flatten() {
        let wide = widest.entry(within).or_insert(0);
        *wide = (*wide).max(space);
    }
    widest.into_iter().collect()
}

/// Whether `needs` asks at least `other`'s spaces, each of its reaches.
fn covers(needs: &[(i64, i64)], other: &[(i64, i64)]) -> bool {
    let asked: HashMap<i64, i64> = needs.iter().copied().collect();
    other
        .iter()
        .all(|(within, space)| asked.get(within).copied().unwrap_or(0) >= *space)
}

/// The entry of `entries`, a layer's limits or resistances, for a cut on
/// `below` through `implant`, which `fields` gives of each entry: the one
/// that names them, else the one that leaves them empty, for every
/// conductor or implant that no other entry names; None if there is no one
/// such entry.
fn entry<'a, T>(
    entries: impl Iterator<Item = &'a T>,
    fields: impl Fn(&T) -> [&str; 2],
    below: &str,
    implant: &str,
) -> Option<&'a T> {
    let wanted = [below, implant];
    let candidates: Vec<(&T, usize)> = entries
        .filter(|entry| {
            fields(entry)
                .iter()
                .zip(wanted)
                .all(|(field, wanted)| field.is_empty() || *field == wanted)
        })
        .map(|entry| {
            (
                entry,
                fields(entry).iter().filter(|f| !f.is_empty()).count(),
            )
        })
        .collect();
    let most = candidates.iter().map(|(_, named)| *named).max()?;
    let mut chosen = candidates.iter().filter(|(_, named)| *named == most);
    match (chosen.next(), chosen.next()) {
        (Some((found, _)), None) => Some(found),
        _ => None,
    }
}

#[cfg(test)]
#[path = "tech_tests.rs"]
mod tests;
