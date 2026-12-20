// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A technique, the widths (decisions/routing.md, "A wire width is a
//! minimum-width statement on nets, `min_width(nets, nm)`, ..."): the segments that a width
//! sizes, its refusals in the lowering's own words, the width that sizes a
//! net as a message names it, and the regions that a via's cuts fill with
//! arrays where segments of a stated width meet it, by the landings' tracks
//! (graph_rows' `Track`). The graph is graph.proto's messages; the
//! request's fields that the widths read (the circuit's module and name,
//! whether the layout is finished, its statements) are their arguments.

use std::collections::{BTreeSet, HashMap};
use std::fmt;

use circuit_rust_proto::ledare::Module;
use exact::{Ordered, floor_div_wide};
use graph_rust_proto::ledare::routing::{Graph, Segment, Via, Width};
use ledare_literals::quoted;
use python_format::{format_g, true_divide};
use shapes::Shape;
use statements::{Stated, routed_width_problem, widened, width_problem};
use tech::Tech;

/// Why the widths can't be read: the lowering's own refusal
/// (`LayoutError`), the rules' (`TechError`), or a via's drawing's.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Rules(tech::Error),
    Draw(devices::Error),
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<devices::Error> for Error {
    fn from(error: devices::Error) -> Error {
        Error::Draw(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Layout(message) => f.write_str(message),
            Error::Rules(error) => write!(f, "{error}"),
            Error::Draw(error) => write!(f, "{error}"),
        }
    }
}

/// `nm` in um, as the failures say a length (failures.py's `um`).
fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

pub use graph_rows::Track;

fn what(w: &Width) -> String {
    if w.label.is_empty() {
        format!("width {}", w.name)
    } else {
        w.label.clone()
    }
}

/// What the widths read of the request: its circuit's module and name,
/// whether its layout is finished, and its statements.
#[derive(Clone, Copy, Debug)]
pub struct Asking<'a> {
    pub module: &'a Module,
    pub name: &'a str,
    pub frozen: bool,
    pub stated: &'a [Stated],
}

/// What `widths` gives: the graph with the segments sized, the segments
/// that widths size, and for each the reason that says its width.
pub type Sized = (Graph, BTreeSet<String>, Ordered<String, String>);

/// The graph with each segment of a net that a width sizes, on a metal
/// from m2 up or on one that the width's layers name, that wide; the
/// segments that widths size; and for each, its width as a reason says it
/// (`widths`). Panics where a segment's net isn't among `nets`, which the
/// graph's check refuses before (`proofs::checked`).
pub fn widths(
    request: Asking<'_>,
    graph: &Graph,
    nets: &HashMap<String, String>,
    pins: &Ordered<String, Shape>,
    drawn: &[Shape],
    continued: &Ordered<String, Vec<String>>,
    tech: &Tech,
) -> Result<Sized, Error> {
    if graph.widths.is_empty() {
        return Ok((graph.clone(), BTreeSet::new(), Ordered::new()));
    }
    let by_net = widths_by_net(request, graph, nets, pins, drawn, tech)?;
    let metals = &tech.pdk().layout.metals;
    let mut segments = Vec::new();
    let mut stated = BTreeSet::new();
    let mut sized = Ordered::new();
    let mut used: BTreeSet<&str> = BTreeSet::new();
    for s in &graph.segments {
        let Some(w) = by_net.get(&nets[&s.start]).map(|&i| &graph.widths[i]) else {
            segments.push(s.clone());
            continue;
        };
        // The rule that Stick's expansion sizes a run's pieces by before it
        // finds their runs, as runs chain segments of one width.
        if straight_runs::stated_width(w, &s.layer, metals).is_none() {
            segments.push(s.clone());
            continue;
        }
        let what = what(w);
        let least = tech.width(&s.layer)?;
        if w.nm < least {
            return Err(Error::Layout(format!(
                "{what}: {} on {} would be {} um wide, under {}'s least width, {} um",
                s.name,
                s.layer,
                um(w.nm),
                s.layer,
                um(least)
            )));
        }
        if s.width != 0 && s.width != w.nm {
            if let Some(origins) = continued.get(&s.name) {
                return Err(Error::Layout(format!(
                    "{what}: {} is {} um wide by continuation of {}, not {} um: a net's wires \
                     are one width",
                    s.name,
                    um(s.width),
                    origins.join(" and "),
                    um(w.nm)
                )));
            }
            return Err(Error::Layout(format!(
                "{what}: {} is {} um wide by its own width, not {} um: a net's wires are one width",
                s.name,
                um(s.width),
                um(w.nm)
            )));
        }
        segments.push(Segment {
            width: w.nm,
            ..s.clone()
        });
        stated.insert(s.name.clone());
        sized.insert(s.name.clone(), format!("{} um wide by {what}", um(w.nm)));
        used.insert(&w.name);
    }
    for w in &graph.widths {
        if !used.contains(w.name.as_str()) {
            // Partial materialization leaves unchosen sites in `graph.sites`;
            // a width whose sized segments live inside those sites is checked
            // on the complete materialized graph once every site is chosen.
            if graph.sites.iter().any(|site| {
                site.alternatives.iter().any(|alt| {
                    alt.segments
                        .iter()
                        .any(|s| straight_runs::stated_width(w, &s.layer, metals).is_some())
                })
            }) {
                continue;
            }
            return Err(Error::Layout(unused_message(w, tech)));
        }
    }
    Ok((
        Graph {
            segments,
            ..graph.clone()
        },
        stated,
        sized,
    ))
}

/// The names of `graph.widths` that size at least one segment of `graph`
/// (`used_names`), used by site lowering to ensure at least one active
/// alternative consumes every width statement unused by the base graph.
pub fn used_names(graph: &Graph, nets: &Ordered<String, String>, tech: &Tech) -> BTreeSet<String> {
    let metals = &tech.pdk().layout.metals;
    let mut used = BTreeSet::new();
    for w in &graph.widths {
        if graph.segments.iter().any(|s| {
            nets.get(s.start.as_str())
                .is_some_and(|net| w.nets.iter().any(|n| n == net))
                && straight_runs::stated_width(w, &s.layer, metals).is_some()
        }) {
            used.insert(w.name.clone());
        }
    }
    used
}

/// The refusal message when a width statement sizes no segment (`unused_message`).
pub fn unused_message(w: &Width, tech: &Tech) -> String {
    let metals = &tech.pdk().layout.metals;
    let layers = if w.layers.is_empty() {
        upper_metals(metals)
    } else {
        w.layers.clone()
    };
    format!(
        "{}: {} {} no segment on {}, so it sizes nothing",
        what(w),
        w.nets.join(", "),
        if w.nets.len() == 1 { "has" } else { "have" },
        layers.join(", ")
    )
}

fn upper_metals(metals: &[String]) -> Vec<String> {
    metals.iter().skip(1).cloned().collect()
}

/// The width that sizes each net, by its place among the graph's widths,
/// each refused where it can't mean anything apart from the segments that
/// it sizes.
fn widths_by_net(
    request: Asking<'_>,
    graph: &Graph,
    nets: &HashMap<String, String>,
    pins: &Ordered<String, Shape>,
    drawn: &[Shape],
    tech: &Tech,
) -> Result<HashMap<String, usize>, Error> {
    let mut known: BTreeSet<&str> = nets.values().map(String::as_str).collect();
    known.extend(pins.iter().map(|(_, s)| s.net.as_str()));
    known.extend(drawn.iter().map(|s| s.net.as_str()));
    let names: Vec<&str> = graph.widths.iter().map(|w| w.name.as_str()).collect();
    let mut by_net: HashMap<String, usize> = HashMap::new();
    for (i, w) in graph.widths.iter().enumerate() {
        let what = what(w);
        if w.name.is_empty()
            || w.name.starts_with('$')
            || names.iter().filter(|n| **n == w.name).count() > 1
        {
            return Err(Error::Layout(format!(
                "width {}: widths need unique, nonempty names without a $ prefix",
                quoted(&w.name)
            )));
        }
        if let Some(wrong) = width_problem(&w.nets, w.nm, &w.layers) {
            return Err(Error::Layout(format!("{what}: {wrong}")));
        }
        let unknown: Vec<&str> = w
            .nets
            .iter()
            .map(String::as_str)
            .filter(|n| !known.contains(n))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if !unknown.is_empty() {
            return Err(Error::Layout(format!(
                "{what}: {} {} no net of the graph, its pins or what is drawn before it",
                unknown.join(" and "),
                if unknown.len() == 1 { "is" } else { "are" }
            )));
        }
        let grid = tech.grid();
        // In i128, as a grid's two steps may pass 64 bits: a width is then
        // an odd number of them, refused as one, not an overflow. The
        // lowering's rules have a grid of more than 0 (the passes' `rules`).
        if i128::from(w.nm) % (2 * i128::from(grid)) != 0 {
            return Err(Error::Layout(format!(
                "{what}: {} um is an odd number of {}'s {grid} nm grid steps, which a wire centred on its points can't be",
                um(w.nm),
                tech.name()
            )));
        }
        for net in &w.nets {
            let other = *by_net.entry(net.clone()).or_insert(i);
            if other != i {
                return Err(Error::Layout(format!(
                    "{what}: {net} is sized by {} too: a net's wires are one width",
                    graph.widths[other].name
                )));
            }
        }
        let statement = widened(&w.nets, w.nm, &w.layers);
        if let Some(wrong) = routed_width_problem(
            tech,
            request.module,
            request.name,
            request.frozen,
            request.stated,
            &statement,
        ) {
            return Err(Error::Layout(if wrong.starts_with(&what) {
                wrong
            } else {
                format!("{what}: {wrong}")
            }));
        }
    }
    Ok(by_net)
}

/// The width that sizes `net`, as a message names it (`named`). Panics
/// where none does: its callers name only a net that a stated width sizes.
pub fn named(widths: &[Width], net: &str) -> String {
    what(
        widths
            .iter()
            .find(|w| w.nets.iter().any(|n| n == net))
            .expect("a width of the net"),
    )
}

pub use placing::Region;

/// Whether a region `side` by `across` inside `inset` on every side holds at
/// least two cuts of size `size` and space `space` (switching to `array_space`
/// when at least `array_cuts` cuts fit each way, matching `primitives::cuts`).
#[allow(clippy::too_many_arguments)]
fn fits_two(
    size: i128,
    space: i128,
    array_space: i128,
    array_cuts: i128,
    side: i128,
    across: i128,
    inset: i128,
) -> bool {
    let w = side - 2 * inset;
    let h = across - 2 * inset;
    if size <= 0 || w < size || h < size || size + space <= 0 {
        return false;
    }
    let count = |span: i128, gap: i128| floor_div_wide(span + gap, size + gap).max(1);
    let mut columns = count(w, space);
    let mut rows = count(h, space);
    if array_space != 0 && columns.min(rows) >= array_cuts {
        if size + array_space <= 0 {
            return false;
        }
        columns = count(w, array_space);
        rows = count(h, array_space);
    }
    columns > 1 || rows > 1
}

/// The regions about `via`'s point that its cuts fill with arrays, by cut:
/// where segments of a stated width meet it (`arrays`), held within the
/// rail (`rails`) or unmatched terminal pin (`terminal_pins`, such as a cell's
/// column pin or an unmatched passive terminal) that it stands at, both ways:
/// across it and along it, so that the pads that the cuts get fit the pin's
/// window; a non-rail terminal pin takes an array only where at least two cuts
/// fit within its metal and the stated wires' width, so narrow pins fall back
/// cleanly to one cut or the two-cut choice; and held across within the track
/// that it lands on, where the cut is next to the track's layer
/// (`landing_layer`), as far as the track's run is wide. `around` gives, by
/// cut, the enclosures of the first via above a matched device's metal
/// (`matched_vias`).
#[allow(clippy::too_many_arguments)]
pub fn arrays(
    tech: &Tech,
    via: &Via,
    meeting: &[Segment],
    stated: &BTreeSet<String>,
    continuing: &BTreeSet<String>,
    terminals: &Ordered<String, Shape>,
    rails: &BTreeSet<String>,
    terminal_pins: &BTreeSet<String>,
    tracks: &Ordered<String, Track>,
    left: &[String],
    around: Option<&devices::primitives::Around>,
) -> Result<Ordered<String, Region>, Error> {
    let mut regions = Ordered::new();
    if stated.is_empty() {
        return Ok(regions);
    }
    let widths: Vec<i64> = meeting
        .iter()
        .filter(|s| stated.contains(&s.name))
        .map(|s| s.width)
        .collect();
    if widths.is_empty() {
        return Ok(regions);
    }
    let track = tracks.get(via.name.as_str());
    let conductors = tech.conductors();
    let mut bottom = via.bottom.clone();
    for index in tech.stack(&via.bottom, &via.top)? {
        let cut = &tech.pdk().layout.cuts[index];
        let (low, high) = (bottom.clone(), cut.above.clone());
        bottom = cut.above.clone();
        let here: Vec<&Segment> = meeting
            .iter()
            .filter(|s| s.layer == low || s.layer == high)
            .collect();
        if here
            .iter()
            .any(|s| !stated.contains(&s.name) && !continuing.contains(&s.name))
        {
            continue;
        }
        if left.contains(&low) || left.contains(&high) {
            continue;
        }
        // In i128, as a width of 64 bits with its margins passes them, and
        // the region's half may too.
        let mut side = i128::from(
            here.iter()
                .map(|s| s.width)
                .min()
                .unwrap_or_else(|| *widths.iter().min().expect("a width")),
        );
        let mut across = side;
        let at = via.at.as_ref().and_then(|at| terminals.get(at));
        let at_here = at.filter(|at| at.layer == low || at.layer == high);
        // As wide as the wires, but within the rail or terminal pin, which
        // holds the pads, both ways: across it, in y where it lies across and
        // in x where it stands upright, and along it, as far as it is long.
        let held = |side: &mut i128, across: &mut i128, at: &Shape| {
            *side = (*side).min(i128::from(at.rect.x1) - i128::from(at.rect.x0));
            *across = (*across).min(i128::from(at.rect.y1) - i128::from(at.rect.y0));
        };
        let mut on_terminal = false;
        if let Some(at) = at_here {
            let name = via.at.as_ref().expect("its terminal");
            if rails.contains(name) {
                held(&mut side, &mut across, at);
            } else if terminal_pins.contains(name) {
                held(&mut side, &mut across, at);
                on_terminal = true;
            } else {
                continue;
            }
        }
        let on_track = graph_rows::landing_layer(via).is_some_and(|l| l == low || l == high);
        if let Some(track) = track.filter(|_| on_track) {
            match &track.run {
                Some(run) if stated.contains(&run[0].name) => {
                    across = across.min(i128::from(run[0].width))
                }
                _ => continue,
            }
        }
        // The inset by which the figure holds the array, past the layers'
        // own (`primitives::array_inset`).
        let joined: Vec<&str> = [low.as_str(), high.as_str()]
            .into_iter()
            .filter(|layer| conductors.contains(layer))
            .collect();
        let figure = around
            .and_then(|around| around.iter().find(|(c, _)| *c == cut.name))
            .map(|(_, figures)| figures.as_slice());
        let inset = i128::from(devices::primitives::array_inset(
            tech, &cut.name, &joined, figure,
        )?);
        let excess = inset
            - i128::from(devices::primitives::array_inset(
                tech, &cut.name, &joined, None,
            )?);
        if excess > 0 {
            side += 2 * excess;
            across += 2 * excess;
            if let Some(at) = at_here {
                // A rail's or terminal pin's metal holds the pads both ways.
                held(&mut side, &mut across, at);
            }
        }
        if on_terminal
            && !fits_two(
                i128::from(cut.size_nm),
                i128::from(cut.space_nm),
                i128::from(cut.array_space_nm),
                i128::from(cut.array_cuts),
                side,
                across,
                inset,
            )
        {
            continue;
        }
        let half = |v: i128| floor_div_wide(v, 2);
        let region = Region {
            x0: half(-side),
            y0: half(-across),
            x1: half(side),
            y1: half(across),
        };
        if region.x0 >= region.x1 || region.y0 >= region.y1 {
            // An empty region panics in the words in which geometry's
            // `Rect` refuses an empty rectangle, its edges in um as `:g`
            // writes them.
            let um = |nm: i128| match i64::try_from(nm) {
                Ok(nm) => format_g(true_divide(nm, 1000)),
                Err(_) => format_g(nm as f64 / 1000.0),
            };
            panic!(
                "empty rectangle ({}, {})-({}, {}) um",
                um(region.x0),
                um(region.y0),
                um(region.x1),
                um(region.y1)
            );
        }
        regions.insert(cut.name.clone(), region);
    }
    Ok(regions)
}

#[cfg(test)]
#[path = "widths_tests.rs"]
mod tests;
