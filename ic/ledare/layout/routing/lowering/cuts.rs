//! The realization's cuts, in Rust (proposals/lowering_in_rust.md, steps 6
//! and 8): of cuts.py, the first vias above a matched device's metal and
//! how their first cut's conductors enclose it (`matched_vias`), which the
//! assembly reads; each via's first cut as many as fit within the shapes
//! that it lands on, after the solve, comes with step 8. The graph is
//! graph.proto's messages; its mappings keep their order of insertion, as
//! the Python's dicts do (`exact::Ordered`).

use std::collections::{BTreeSet, HashMap};

use devices::primitives::Around;
use exact::{Ordered, floor_div_wide};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node};
use placing::Region;
use request::Request;
use shapes::Shape;
use tech::Tech;

/// The first vias above a matched device's metal, as `primitives.via`'s
/// `around` takes them, by via; and by pin, the squares within which the
/// cut of each that stands at the pin stands, about the pin's point, each
/// exact, as the Python's `Rect` of ints is.
pub type Matched = (Ordered<String, Around>, Ordered<String, Vec<Region>>);

/// The first vias above a matched device's metal (`matched_vias`): by name,
/// how far each one's first cut's conductors must enclose that cut on every
/// side, by the cut's name and the conductor's, its bottom's then the
/// cut's top's; and by pin, where the cut of each that stands at the pin
/// must stand within it, about the pin's point. They are, where the PDK
/// gives figures for a matched device's cuts (`Tech::matched_enclosure`),
/// the vias whose lowest metal the routing joins to a matched device's
/// strap or head on its layer (`_joined_vias`), and the vias at a pin of a
/// matched device's metal, a resistor's terminal, whose pad below stays one
/// cut's, the cut kept within the pin's metal by the figure instead. The
/// rules' error where the PDK's answer gives no figure.
pub fn matched_vias(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    pins: &Ordered<String, Shape>,
    tech: &Tech,
) -> Result<Matched, tech::Error> {
    let native = request.placed.native_rows.as_ref();
    // The pins of a matched device's metal: the native rows' that they mark
    // so, and the heads of the matched resistors that `Layout.resistors`
    // drew.
    let heads = &request.placed.matched_terminals;
    let drawn: BTreeSet<&str> = pins
        .iter()
        .filter(|(_, shape)| heads.contains(*shape))
        .map(|(name, _)| name.as_str())
        .collect();
    let mut matched: BTreeSet<String> = native.map(|n| n.matched()).unwrap_or_default();
    matched.extend(drawn.iter().map(|n| n.to_string()));
    let mut found = Ordered::new();
    let mut within: Ordered<String, Vec<Region>> = Ordered::new();
    if matched.is_empty() {
        return Ok((found, within));
    }
    let on_matched = |name: Option<&str>| match name.and_then(|n| nodes.get(n)) {
        Some(Node {
            kind: Some(Kind::Pin(pin)),
            ..
        }) => matched.contains(&pin.source),
        _ => false,
    };
    // Every via that stands on the metal that the routing joins to a
    // matched device's on its layer.
    let mut layers: BTreeSet<&str> = native
        .iter()
        .flat_map(|n| &n.rows)
        .flat_map(|r| &r.contacts)
        .filter(|c| c.matched)
        .map(|c| c.shape.layer.as_str())
        .collect();
    // Python's KeyError where a drawn name is no pin: each is `pins`' own.
    layers.extend(
        drawn
            .iter()
            .map(|n| pins.get(*n).expect("a pin").layer.as_str()),
    );
    let landings = joined_vias(graph, nodes, &matched, &layers);
    let cuts = &tech.pdk().layout.cuts;
    for node in &graph.nodes {
        let Some(Kind::Via(via)) = &node.kind else {
            continue;
        };
        let at_pin = on_matched(via.at.as_deref());
        if !landings.contains(via.name.as_str()) && !at_pin {
            continue;
        }
        // Python's IndexError where the stack has no cut: the reading
        // refuses a via whose layers aren't ordered.
        let cut = &cuts[*tech.stack(&via.bottom, &via.top)?.first().expect("a cut")];
        // The via's bottom and the metal above its first cut, two layers.
        let mut figures: Vec<(String, i64)> = Vec::new();
        for layer in [&via.bottom, &cut.above] {
            figures.push((layer.clone(), tech.matched_enclosure(layer, &cut.name)?));
        }
        if figures.iter().all(|&(_, figure)| figure == 0) {
            continue;
        }
        if at_pin && let Some(at) = &via.at {
            let place = figures
                .iter()
                .position(|(l, _)| *l == via.bottom)
                .expect("the bottom's figure");
            let below = tech.snap_up(figures.remove(place).1)?;
            if below != 0 {
                // `Rect.centered(0, 0, size, size)`, which refuses a cut of
                // no size, a ValueError, in its words.
                let size = i128::from(cut.size_nm);
                let low = -floor_div_wide(size, 2);
                let square = Region {
                    x0: low,
                    y0: low,
                    x1: low + size,
                    y1: low + size,
                };
                if size <= 0 {
                    panic!("empty rectangle {}", square.text());
                }
                within
                    .setdefault(at.clone(), Vec::new)
                    .push(square.grown(below.into()));
            }
        }
        found.insert(via.name.clone(), vec![(cut.name.clone(), figures)]);
    }
    Ok((found, within))
}

/// The vias of `graph` whose bottom's metal, on one of `layers`, joins a
/// pin of one of `sources`, native metal, on its layer (`_joined_vias`):
/// through the segments on that layer, the accesses' escapes, the vias at a
/// pin or on a track, and the pins of one native metal. A set, whose order
/// reaches nothing, as what a walk reaches is the same in any order.
fn joined_vias<'g>(
    graph: &'g Graph,
    nodes: &Ordered<String, Node>,
    sources: &BTreeSet<String>,
    layers: &BTreeSet<&str>,
) -> BTreeSet<&'g str> {
    let mut links: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    let mut link = |a: &'g str, b: &'g str| {
        links.entry(a).or_default().insert(b);
        links.entry(b).or_default().insert(a);
    };
    let bottom_of = |name: &str| match nodes.get(name) {
        Some(Node {
            kind: Some(Kind::Via(via)),
            ..
        }) => Some(via.bottom.clone()),
        _ => None,
    };
    for segment in &graph.segments {
        if layers.contains(segment.layer.as_str()) {
            link(&segment.start, &segment.end);
        }
    }
    for access in &graph.accesses {
        if bottom_of(&access.landing).is_some_and(|b| layers.contains(b.as_str())) {
            link(&access.pin, &access.landing);
        }
    }
    let mut by_source: Ordered<&str, Vec<&str>> = Ordered::new();
    for node in &graph.nodes {
        match &node.kind {
            Some(Kind::Pin(pin)) => by_source.setdefault(&pin.source, Vec::new).push(&pin.name),
            Some(Kind::Via(via)) if layers.contains(via.bottom.as_str()) => {
                if let Some(at) = &via.at {
                    link(&via.name, at);
                }
                if let Some(on) = via.on.as_option() {
                    link(&via.name, &on.first);
                    link(&via.name, &on.second);
                }
            }
            _ => {}
        }
    }
    for (_, names) in by_source.iter() {
        for name in &names[1..] {
            link(names[0], name);
        }
    }
    let mut frontier: Vec<&str> = sources
        .iter()
        .flat_map(|source| by_source.get(source.as_str()).into_iter().flatten())
        .copied()
        .collect();
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    while let Some(name) = frontier.pop() {
        if !reached.insert(name) {
            continue;
        }
        // A via joins its bottom's metal, not the layers above it.
        if bottom_of(name).is_some_and(|b| !layers.contains(b.as_str())) {
            continue;
        }
        frontier.extend(
            links
                .get(name)
                .into_iter()
                .flatten()
                .filter(|n| !reached.contains(*n)),
        );
    }
    reached
        .into_iter()
        .filter(|name| bottom_of(name).is_some_and(|b| layers.contains(b.as_str())))
        .collect()
}

#[cfg(test)]
#[path = "cuts_tests.rs"]
mod tests;
