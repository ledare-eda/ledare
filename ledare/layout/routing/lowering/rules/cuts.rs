// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The realization's cuts: the first vias above a matched device's metal
//! and how their first cut's conductors enclose it (`matched_vias`;
//! decisions/routing.md, "A matched device's first vias, ..."),
//! which the assembly reads; and each via's first cut, as many as fit
//! within the shapes that it lands on, after the solve, the vias that a
//! correspondence pairs as many as each of them keeps (`contact_cuts`;
//! "The lowering makes room for a second cut at every via that would make a
//! ..."), which the drawing reads, with the metal that encloses a matched
//! device's first vias' cuts by the PDK's figure and its joins to its net's
//! metal. The graph is graph.proto's messages; its mappings keep their
//! order of insertion (`exact::Ordered`), so that what the crate gives
//! follows the graph's order, never a hash's. The cuts that a via's room
//! holds are exact, in i128: a cut placed past a shape's edges by an
//! enclosure below 0 may pass 64 bits, which a footprint holds in its
//! offsets until a shape takes them (`Footprint::shape`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::convert::Infallible;

use cut_room::{Edges, Enclosures, Range};
use devices::primitives::Around;
use exact::{Ordered, floor_div_wide};
use geometry::{Rect, covered};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node, Via};
use pdk_rust_proto::ledare::Cut;
use placing::{Coordinates, Expr, Footprint, Region};
use request::Request;
use shapes::Shape;
use spacings::{Asked, asked};
use statements::Shielded;
use straight_runs::landing_layer;
use tech::Tech;

/// The first vias above a matched device's metal, as `primitives.via`'s
/// `around` takes them, by via; and by pin, the squares within which the
/// cut of each that stands at the pin stands, about the pin's point, each
/// exact, a [`Region`] in i128, as a cut's size grown by the figure may
/// pass 64 bits.
pub type Matched = (Ordered<String, Around>, Ordered<String, Vec<Region>>);

/// The first vias above a matched device's metal (`matched_vias`): by name,
/// how far each one's first cut's conductors must enclose that cut on every
/// side, by the cut's name and the conductor's, its bottom's then the cut's
/// top's; and by pin, where the cut of each that stands at the pin must
/// stand within it, about the pin's point. They are, where the PDK gives
/// figures for a matched device's cuts (`Tech::matched_enclosure`), the
/// vias whose lowest metal the routing joins to a matched device's strap or
/// head on its layer ([`joined_vias`]), and the vias at a pin of a matched
/// device's metal, a resistor's terminal, whose pad below stays one cut's,
/// the cut kept within the pin's metal by the figure instead. The rules'
/// error where the PDK's answer gives no figure; refused, a LayoutError,
/// where a cut of no size or less, or the figure below 0, leaves the square
/// or its room empty, as no rectangle is.
pub fn matched_vias(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    pins: &Ordered<String, Shape>,
    tech: &Tech,
) -> Result<Matched, Error> {
    let native = request.placed.native_rows.as_ref();
    // The pins of a matched device's metal: the native rows' that they mark
    // so, and those of the request's matched terminals, which only
    // `Layout`'s own `resistors`, since deleted, gave.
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
    // matched device's on its layer, walked per `(node, layer)` so same-layer
    // paths through an upper pad (top landing or copper group) reach downstream
    // vias without crossing cut layers.
    let mut matched_on: BTreeSet<(String, String)> = native
        .iter()
        .flat_map(|n| &n.rows)
        .flat_map(|r| &r.contacts)
        .filter(|c| c.matched)
        .map(|c| (c.name.clone(), c.shape.layer.clone()))
        .collect();
    // Each of `drawn` is a name of `pins`, which it is taken from.
    matched_on.extend(
        drawn
            .iter()
            .map(|n| ((*n).to_string(), pins.get(*n).expect("a pin").layer.clone())),
    );
    let landings = joined_vias(graph, nodes, &matched_on, tech);
    let cuts = &tech.pdk().layout.cuts;
    for node in &graph.nodes {
        let Some(Kind::Via(via)) = &node.kind else {
            continue;
        };
        let at_pin = on_matched(via.at.as_deref());
        if !landings.contains(via.name.as_str()) && !at_pin {
            continue;
        }
        // A via's stack holds a cut: the reading refuses a via whose layers
        // aren't ordered.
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
                // Refused, as the request's failure, where the square or
                // its room would be empty, as no rectangle is: the
                // descriptor, which the decoding takes as it is, may give a
                // cut of no size or a figure below 0.
                let size = i128::from(cut.size_nm);
                if size <= 0 {
                    return Err(Error::Layout(format!(
                        "{}: its {} cut {size} nm wide, which no square holds",
                        via.name, cut.name
                    )));
                }
                if size + 2 * i128::from(below) <= 0 {
                    return Err(Error::Layout(format!(
                        "{}: its {} cut held within its pin by {below} nm on every side, the \
                         PDK's figure for a matched device's cuts by {}, which leaves no room",
                        via.name, cut.name, via.bottom
                    )));
                }
                // `Rect.centered(0, 0, size, size)`.
                let low = -floor_div_wide(size, 2);
                let square = Region {
                    x0: low,
                    y0: low,
                    x1: low + size,
                    y1: low + size,
                };
                within
                    .setdefault(at.clone(), Vec::new)
                    .push(square.grown(below.into()));
            }
        }
        found.insert(via.name.clone(), vec![(cut.name.clone(), figures)]);
    }
    Ok((found, within))
}

/// The vias of `graph` whose bottom's metal joins a pin of one of `sources`
/// (each `(source, layer)` of matched native metal) on that same layer:
/// walked over `(node, layer)` edges — segments on the layer, accesses'
/// escapes, pins of one native metal, vias at a pin or junction on every metal
/// of their stack, landings on their track's layer (`landing_layer`, bottom or
/// top), and all members of a copper group on its layer — then filtered to
/// vias whose bottom is the reached layer. Walking `(node, layer)` lets a
/// same-layer path pass through a via's upper pad (such as a top-layer track
/// landing in a copper group) to reach a downstream via whose bottom is that
/// layer, without crossing between layers through a via's cuts. A set, whose
/// order reaches nothing, as what a walk reaches is the same in any order.
fn joined_vias<'g>(
    graph: &'g Graph,
    nodes: &Ordered<String, Node>,
    sources: &BTreeSet<(String, String)>,
    tech: &Tech,
) -> BTreeSet<&'g str> {
    let layers: BTreeSet<&str> = sources.iter().map(|(_, l)| l.as_str()).collect();
    let mut links: HashMap<(&'g str, &str), BTreeSet<(&'g str, &str)>> = HashMap::new();
    let mut link = |a: &'g str, b: &'g str, layer: &str| {
        if let Some(&l) = layers.get(layer) {
            links.entry((a, l)).or_default().insert((b, l));
            links.entry((b, l)).or_default().insert((a, l));
        }
    };
    let bottom_of = |name: &str| match nodes.get(name) {
        Some(Node {
            kind: Some(Kind::Via(via)),
            ..
        }) => Some(via.bottom.as_str()),
        _ => None,
    };
    let metals = &tech.pdk().layout.metals;
    let index_of = |layer: &str| metals.iter().position(|m| m == layer);
    for segment in &graph.segments {
        link(&segment.start, &segment.end, &segment.layer);
    }
    for access in &graph.accesses {
        if let Some(bottom) = bottom_of(&access.landing) {
            link(&access.pin, &access.landing, bottom);
        }
    }
    let mut by_source: Ordered<&str, Vec<&'g str>> = Ordered::new();
    for node in &graph.nodes {
        match &node.kind {
            Some(Kind::Pin(pin)) => by_source.setdefault(&pin.source, Vec::new).push(&pin.name),
            Some(Kind::Via(via)) => {
                if let Some(at) = &via.at
                    && let (Some(lo), Some(hi)) = (index_of(&via.bottom), index_of(&via.top))
                    && lo <= hi
                {
                    for metal in &metals[lo..=hi] {
                        link(&via.name, at, metal);
                    }
                }
                if let (Some(on), Some(layer)) = (via.on.as_option(), landing_layer(via)) {
                    link(&via.name, &on.first, layer);
                    link(&via.name, &on.second, layer);
                }
            }
            _ => {}
        }
    }
    for (_, names) in by_source.iter() {
        for &layer in &layers {
            for name in &names[1..] {
                link(names[0], name, layer);
            }
        }
    }
    // A copper group's members are one conductor on its layer, segments by
    // their start and every member via (whether the layer is its bottom, an
    // intermediate layer, or its top).
    for group in graph
        .copper_groups
        .iter()
        .filter(|g| layers.contains(g.layer.as_str()))
    {
        let points: Vec<&'g str> = group
            .members
            .iter()
            .filter_map(|m| match graph.segments.iter().find(|s| s.name == *m) {
                Some(s) => Some(s.start.as_str()),
                None => nodes
                    .get(m.as_str())
                    .is_some_and(|n| matches!(n.kind, Some(Kind::Via(_))))
                    .then_some(m.as_str()),
            })
            .collect();
        for pair in points.windows(2) {
            link(pair[0], pair[1], &group.layer);
        }
    }
    let mut frontier: Vec<(&'g str, &str)> = sources
        .iter()
        .flat_map(|(source, layer)| {
            let l = layers.get(layer.as_str()).copied();
            by_source
                .get(source.as_str())
                .into_iter()
                .flatten()
                .filter_map(move |&pin| l.map(|l| (pin, l)))
        })
        .collect();
    let mut reached: BTreeSet<(&'g str, &str)> = BTreeSet::new();
    while let Some(state) = frontier.pop() {
        if !reached.insert(state) {
            continue;
        }
        frontier.extend(
            links
                .get(&state)
                .into_iter()
                .flatten()
                .filter(|next| !reached.contains(*next)),
        );
    }
    reached
        .into_iter()
        .filter(|(name, layer)| bottom_of(name) == Some(*layer))
        .map(|(name, _)| name)
        .collect()
}

/// Why `contact_cuts` can't draw a via's cuts: a refusal of the request in
/// the lowering's words (a `LayoutError`), as cut_room's of a shape, a cut
/// or bounds off the grid, or of cuts at a pitch that isn't positive, or a
/// footprint's shape past 64 bits (`Footprint::shape`); or the rules'
/// error.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Rules(tech::Error),
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<placing::Wider> for Error {
    fn from(error: placing::Wider) -> Error {
        match error {
            placing::Wider::Layout(text) => Error::Layout(text),
            placing::Wider::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<devices::Error> for Error {
    fn from(error: devices::Error) -> Error {
        match error {
            devices::Error::Tech(error) => Error::Rules(error),
            // The shields' check's other errors, a bug's, which the rules
            // don't raise.
            other => panic!("{other}"),
        }
    }
}

impl From<statements::Unshielded> for Error {
    fn from(error: statements::Unshielded) -> Error {
        match error {
            statements::Unshielded::Draw(error) => Error::from(error),
            // The shields' check's refusal of a name with a space, a
            // LayoutError.
            statements::Unshielded::Refused(words) => Error::Layout(words),
        }
    }
}

/// A contact's via, as `contact_cuts` fills it: its one cut, by its place
/// among the footprints, of the cut layer `cut`, at `rect`, on its net, and
/// the shapes that the cut lands on, of the conductor below and the
/// conductor above, sorted; how far each must enclose the cuts; and, for
/// the first via above a matched device's metal, how far each must enclose
/// every cut on every side (`around`), else 0; and the two conductors,
/// below and above.
struct Contact<'t> {
    single: usize,
    cut: &'t Cut,
    rect: Rect,
    net: String,
    lows: Vec<Rect>,
    highs: Vec<Rect>,
    enclosures: Enclosures,
    around: (i64, i64),
    layers: (String, String),
    /// Exact rectilinear checked-site regions and their layers when this via
    /// stands at one or more checked sites (independently per conductor layer),
    /// used to clip cuts, verify cut enclosure, and bound added matched metal
    /// to each exact region.
    site_regions: Vec<(String, physical_interface::Region)>,
}

/// A single pin's window and optional exact checked-site region on a conductor
/// layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteClamp {
    pub window: Option<Shape>,
    pub region: Option<physical_interface::Region>,
}

/// Per-`(via, layer)` pin-window and exact checked-site constraints for cut
/// filling. Direct terminal landings (`via.at`) and all `access()` landings
/// sharing the via are kept separate so each bypassed `access()` source never
/// narrows another active site when the landing cut stands outside it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinLanding {
    pub direct: Option<SiteClamp>,
    pub access: Vec<SiteClamp>,
}

/// The cuts that `contact_cuts` fills, by contact, in the contacts' order,
/// the graph's: it inserts them by contact and deletes or replaces them in
/// place, so that a map by the contact's place keeps that order.
type Filled = BTreeMap<usize, Vec<Edges>>;

/// The metal that encloses each matched contact's cuts by the figure, by
/// contact, in the contacts' order, as `Filled` keeps its cuts.
type Metal = BTreeMap<usize, Vec<Shape>>;

/// `footprints` with each via's first cut, between its bottom layer and
/// the next, as many cuts as fit (`cut_room::places`) within the shapes of
/// its net that its one cut lands on, as the solve placed them at
/// `coordinates`, of each layer (`contact_cuts`): below, the native metal
/// that the rows drew, for a contact's via, an access's landing, which must
/// land on it, and the wires and the via's pad; above, the segment that it
/// joins and the via's pad. Each keeps the layer's space from every cut
/// drawn before the lowering (`base_shapes`) and every one cut that the
/// lowering drew. A via at a pin whose metal holds it, a passive row's or a
/// cell's terminal or a row of cells' rail pin (`windows`, [`pin_windows`]),
/// fills only within that pin's window as the rows moved it, every cut and
/// its enclosure by the pin's layer, where that layer is one of its first
/// cut's two conductors, the via's bottom or the metal right above the cut:
/// a child's metal of the pin's net beside the pin is the child's, not a
/// landing's, and the lowering held the via's pad within the pin
/// (stick_format.md, "Rows of cells"). A stacked via whose pin is above its
/// first cut's conductors fills that cut as any other. Where fewer than two fit, or a
/// landing's cut lands on no native metal, its one cut stays where it was.
/// The vias whose cuts the solve chose two are drawn two cuts already, which
/// this leaves.
///
/// The first via above a matched device's metal (`around`) holds every cut
/// that it fills to the PDK's figure on every side, by each conductor, as
/// its one cut's pads do: its cuts stand on its one cut's line across a
/// shape narrower than a cut and the figure each side (`on_line`), and the
/// metal that encloses them is drawn on each layer, the least rectangle
/// around them and the one cut's pad, where it keeps from every other
/// net's shape there the space that the separation proof holds between
/// their nets' shapes, a spacing's or the drawn space among them (`space`,
/// `spaced`); where it doesn't, the cuts furthest from the one cut go,
/// until it does or one is left, which stays where it was
/// (`matched_metal`). Two nets' such metal nearer than that space both
/// keep their one cut (`apart`). Metal of one net that comes nearer such a
/// rectangle than the layer's space, or the wide metal's, is joined to it
/// (`joined`); a matched via whose metal it would join across less than
/// the layer's least width, or whose joins would leave a gap of their own
/// beside its net's metal, keeps its one cut (`unjoined`).
///
/// Contacts' vias of one net whose cuts land on one shape below and one
/// above share it, each filling its side of the line halfway between their
/// cuts (`halfway`); two vias' cuts that still come nearer than the space
/// both keep their one cut (`clashing`). The whole drawing, every via's
/// cuts, its metal and the joins, keeps the layout's `shields` as the
/// shapes kept them (`Shields`), where the vias without whose additions
/// their check finds less, or all where none is, lose their furthest cuts
/// until it does.
///
/// The vias that the graph's correspondences pair, transitively
/// (`via_choices::mirror_groups`), keep one count: after the fill, after
/// the matched metal and before each later check, a via that keeps more
/// cuts than another of its group loses its furthest ones, those as far
/// alike, until none keeps more (`thinned_together`), so that mirror
/// images with unlike neighbours keep alike what the most crowded of them
/// keeps. Where one keeps its one cut, so do the others. A via whose cuts
/// are the solve's room of two isn't counted, as this leaves those; a via
/// that no correspondence pairs is thinned as alone.
#[allow(clippy::too_many_arguments)]
pub fn contact_cuts(
    tech: &Tech,
    graph: &Graph,
    nets: &Ordered<String, String>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
    coordinates: &Coordinates,
    around: &Ordered<String, Around>,
    spaced: Option<&Asked>,
    shields: &[Shielded],
    pin_landings: &Ordered<(String, String), PinLanding>,
) -> Result<Vec<Footprint>, Error> {
    let mut base: HashMap<&str, Vec<&Shape>> = HashMap::new();
    for shape in base_shapes {
        base.entry(shape.layer.as_str()).or_default().push(shape);
    }
    let mut routed: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, f) in footprints.iter().enumerate() {
        routed.entry(f.layer.as_str()).or_default().push(k);
    }
    let landings: BTreeSet<&str> = graph.accesses.iter().map(|a| a.landing.as_str()).collect();
    let kept_off = plates_kept_off(tech, base_shapes);
    let given = Given {
        tech,
        footprints,
        coordinates,
        base: &base,
        routed: &routed,
        kept_off: &kept_off,
    };
    let mut contacts = Vec::new();
    // The contacts' places by their vias' names, and the vias that keep the
    // one cut of their own that `contact` leaves out.
    let mut places: HashMap<&str, usize> = HashMap::new();
    let mut singles: BTreeSet<&str> = BTreeSet::new();
    for node in &graph.nodes {
        let Some(Kind::Via(via)) = &node.kind else {
            continue;
        };
        let (cut, own) = first_cuts(&given, via)?;
        // A via of no one cut of its own on that layer, the solve's room of
        // two, isn't filled.
        let [single] = own[..] else {
            continue;
        };
        match contact(
            &given,
            via,
            cut,
            single,
            nets,
            around,
            &landings,
            pin_landings,
        )? {
            Some(contact) => {
                places.insert(&via.name, contacts.len());
                contacts.push(contact);
            }
            None => {
                singles.insert(&via.name);
            }
        }
    }
    let together = mirrored(graph, &places, &singles);
    let mut filled = fitting_cuts(&given, &contacts)?;
    // Mirror images keep one count: none more cuts than another keeps,
    // here and after each step below that may leave some fewer.
    thinned_together(&together, &contacts, &mut filled, &mut Metal::new());
    // Two vias' cuts nearer than the space, which the line halfway between
    // vias that share their shapes, and metal's space between vias of two
    // nets, keep apart: both keep their one cut, as neither comes first.
    for n in clashing(&contacts, &filled) {
        filled.remove(&n);
    }
    // The metal that encloses a matched via's cuts by the figure, on each
    // layer, where it keeps the layer's space from every other net's shape;
    // else the cuts furthest from the one cut go, those as far alike, so
    // that mirror images stay mirror images.
    let mut metal = matched_metal(&given, &contacts, &mut filled, spaced)?;
    thinned_together(&together, &contacts, &mut filled, &mut metal);
    // Two nets' such metal nearer each other than the space: both keep
    // their one cut, as neither comes first.
    for n in apart(tech, &contacts, &metal, spaced)? {
        filled.remove(&n);
        metal.remove(&n);
    }
    // A via whose metal its net's metal would leave a gap beside, which no
    // join closes, keeps its one cut; again until none does, as the metal
    // that one leaves out may have covered another's gap. And the whole
    // drawing, every via's cuts, its metal and the joins, keeps the shields
    // as the shapes kept them: else the vias whose additions the shields'
    // check needs to find more lose their furthest cuts, all of them, as
    // none comes first, until it finds no more. Each round first thins
    // mirror images to one count again.
    let mut shielding = Shields {
        tech,
        shields,
        base: base_shapes,
        footprints,
        coordinates,
        found: None,
    };
    loop {
        loop {
            thinned_together(&together, &contacts, &mut filled, &mut metal);
            let refused = unjoined(&given, &metal)?;
            if refused.is_empty() {
                break;
            }
            for n in refused {
                filled.remove(&n);
                metal.remove(&n);
            }
        }
        let out = drawing(&given, &contacts, &filled, &metal)?;
        let added = shielding.added(&out)?;
        if added.is_empty() {
            return Ok(out);
        }
        let mut needed = BTreeSet::new();
        for &i in filled.keys() {
            let without: Filled = filled
                .iter()
                .filter(|&(&j, _)| j != i)
                .map(|(&j, cuts)| (j, cuts.clone()))
                .collect();
            let bare: Metal = metal
                .iter()
                .filter(|&(&j, _)| j != i)
                .map(|(&j, shapes)| (j, shapes.clone()))
                .collect();
            let found = shielding.added(&drawing(&given, &contacts, &without, &bare)?)?;
            // A proper subset.
            if found.len() < added.len() && found.is_subset(&added) {
                needed.insert(i);
            }
        }
        let shrinking: Vec<usize> = if needed.is_empty() {
            filled.keys().copied().collect()
        } else {
            needed.into_iter().collect()
        };
        for i in shrinking {
            shrink(&contacts[i], i, &mut filled, &mut metal);
        }
    }
}

/// What `contact_cuts`' helpers read: the rules, the footprints as the
/// solve placed them at `coordinates`, and the shapes drawn before the
/// lowering and the footprints' places among them, by layer.
struct Given<'a> {
    tech: &'a Tech,
    footprints: &'a [Footprint],
    coordinates: &'a Coordinates,
    base: &'a HashMap<&'a str, Vec<&'a Shape>>,
    routed: &'a HashMap<&'a str, Vec<usize>>,
    /// What a filled cut keeps the cut layer's space from beyond its own
    /// layer's cuts, by the cut layer ([`plates_kept_off`]).
    kept_off: &'a HashMap<String, Vec<Rect>>,
}

/// What each cut layer's filled cuts keep its space from, beyond the cuts
/// drawn before on its layer, by the cut layer: a MIM capacitor's top
/// plate drawn before the lowering, grown by as much as its space from a
/// cut on the plate cut's GDS layer (`spacing::plate_cut_space`) passes
/// the cut's own, so that a filled cut keeps it as the proof keeps the
/// solve's one cut (gf180mcuD's MIMTM.5); and of a cut on a bottom plate's
/// metal, the plate's reach as the decks grow it (`spacing::deck_plates`),
/// as the proof keeps the routing's metal out of it, so that no filled cut
/// stands where MIMTM.2 asks 0.4 um of Metal4 around it.
fn plates_kept_off(tech: &Tech, base_shapes: &[Shape]) -> HashMap<String, Vec<Rect>> {
    let views: Vec<spacing::Shape> = base_shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let plates = spacing::deck_plates(tech, &views);
    let mut kept: HashMap<String, Vec<Rect>> = HashMap::new();
    for cut in &tech.pdk().layout.cuts {
        let mut found: Vec<Rect> = Vec::new();
        for shape in base_shapes {
            let space = spacing::plate_cut_space(tech, &cut.name, &shape.layer);
            if space > 0 && shape.layer != cut.name {
                let grow = (space - cut.space_nm).max(0);
                if let Ok(rect) = shape.rect.grown(grow, grow) {
                    found.push(rect);
                }
            }
        }
        for plate in &plates {
            if cut.below.iter().any(|b| b == plate.layer) {
                found.extend(plate.reaches.iter().copied());
            }
        }
        if !found.is_empty() {
            kept.insert(cut.name.clone(), found);
        }
    }
    kept
}

impl Given<'_> {
    /// The footprint at `k` where the solve put it (`at`).
    fn at(&self, k: usize) -> Result<Rect, Error> {
        Ok(self.shape_of(&self.footprints[k])?.rect)
    }

    /// `f` where the solve put it (`at`): refused past 64 bits
    /// (`Footprint::shape`).
    fn shape_of(&self, f: &Footprint) -> Result<Shape, Error> {
        f.shape(self.coordinates).map_err(Error::Layout)
    }

    /// The shapes drawn before the lowering on `layer`.
    fn base_on(&self, layer: &str) -> &[&Shape] {
        self.base.get(layer).map_or(&[], Vec::as_slice)
    }

    /// The places of the footprints on `layer`.
    fn routed_on(&self, layer: &str) -> &[usize] {
        self.routed.get(layer).map_or(&[], Vec::as_slice)
    }
}

/// Maps each `access()` landing via name to all target pin names sharing it,
/// in graph order without duplicates.
fn access_pins(graph: &Graph) -> HashMap<&str, Vec<&str>> {
    let mut found: HashMap<&str, Vec<&str>> = HashMap::new();
    for a in &graph.accesses {
        let entry = found.entry(a.landing.as_str()).or_default();
        if !entry.contains(&a.pin.as_str()) {
            entry.push(a.pin.as_str());
        }
    }
    found
}

/// Per-`(via, layer)` pin windows and exact checked-site regions for every
/// via standing at a passive row's or cell's terminal, a row of cells' rail
/// pin, or an `access()` landing pin, tracked independently per conductor
/// layer so a via directly at an upper-layer terminal that also lands an
/// `access()` from a lower-layer site keeps both layers' constraints.
pub fn pin_landings(
    request: &Request,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    pin_sites: &Ordered<String, lowered_rows::SiteInfo>,
) -> Ordered<(String, String), PinLanding> {
    let mut found: Ordered<(String, String), PinLanding> = Ordered::new();
    let within: BTreeSet<String> = request
        .placed
        .native_rows
        .as_ref()
        .map_or_else(BTreeSet::new, |native| native.within());
    let mut sources: HashMap<&str, &str> = HashMap::new();
    for node in &graph.nodes {
        if let Some(Kind::Pin(pin)) = &node.kind {
            sources.insert(pin.name.as_str(), pin.source.as_str());
        }
    }
    let accesses = access_pins(graph);
    let merge_clamp = |slot: &mut Option<SiteClamp>, incoming: SiteClamp| {
        if let Some(existing) = slot {
            if let (Some(a), Some(b)) = (&existing.window, &incoming.window)
                && let Ok(inter) = Rect::checked(
                    a.rect.x0.max(b.rect.x0),
                    a.rect.y0.max(b.rect.y0),
                    a.rect.x1.min(b.rect.x1),
                    a.rect.y1.min(b.rect.y1),
                )
            {
                existing.window = Some(Shape::new(&a.layer, inter, &a.net));
            } else if existing.window.is_none() {
                existing.window = incoming.window;
            }
            existing.region = match (&existing.region, incoming.region) {
                (Some(a), Some(b)) => Some(a.intersect(&b)),
                (Some(a), None) => Some(a.clone()),
                (None, b) => b,
            };
        } else {
            *slot = Some(incoming);
        }
    };
    let mut insert = |via_name: &str, pin_name: &str, from_access: bool| {
        let Some(terminal) = terminals.get(pin_name) else {
            return;
        };
        let window = sources
            .get(pin_name)
            .is_some_and(|s| within.contains(*s))
            .then(|| terminal.clone());
        let region = pin_sites.get(pin_name).map(|s| s.region.clone());
        if window.is_none() && region.is_none() {
            return;
        }
        let clamp = SiteClamp { window, region };
        let key = (via_name.to_string(), terminal.layer.clone());
        let entry = found.setdefault(key, PinLanding::default);
        if from_access {
            if !entry.access.contains(&clamp) {
                entry.access.push(clamp);
            }
        } else {
            merge_clamp(&mut entry.direct, clamp);
        }
    };
    for node in &graph.nodes {
        let Some(Kind::Via(via)) = &node.kind else {
            continue;
        };
        let direct = via
            .at
            .as_deref()
            .filter(|at| terminals.contains_key(*at) || pin_sites.contains_key(*at));
        if let Some(at) = direct {
            insert(&via.name, at, false);
        }
        for &acc in accesses.get(via.name.as_str()).into_iter().flatten() {
            if Some(acc) != direct {
                insert(&via.name, acc, true);
            }
        }
    }
    found
}

/// `via`'s first cut, between its bottom layer and the next, and the places
/// of its own footprints on that cut's layer.
fn first_cuts<'t>(given: &Given<'t>, via: &Via) -> Result<(&'t Cut, Vec<usize>), Error> {
    let tech = given.tech;
    // A via's stack holds a cut: the reading refuses a via whose layers
    // aren't ordered.
    let cut = &tech.pdk().layout.cuts[*tech.stack(&via.bottom, &via.top)?.first().expect("a cut")];
    let own = given
        .routed_on(&cut.name)
        .iter()
        .copied()
        .filter(|&k| given.footprints[k].owner == via.name)
        .collect();
    Ok((cut, own))
}

/// `via`'s first cut, `cut`, as `contact_cuts` fills it: its one cut, its
/// footprint at `single`, the shapes of its net that it lands on below and
/// above, each on its one cut's line where a matched via's figure holds it
/// (`on_line`), and how far each must enclose its cuts, by the PDK and by a
/// matched device's figure of `around`, the shapes on its pin's layer,
/// below or above, cut to the pin's window where `windows` gives one; None
/// where an access's landing (`landings`) lands on no native metal of its
/// net.
#[allow(clippy::too_many_arguments)]
fn contact<'t>(
    given: &Given<'t>,
    via: &Via,
    cut: &'t Cut,
    single: usize,
    nets: &Ordered<String, String>,
    around: &Ordered<String, Around>,
    landings: &BTreeSet<&str>,
    pin_landings: &Ordered<(String, String), PinLanding>,
) -> Result<Option<Contact<'t>>, Error> {
    let tech = given.tech;
    // `proofs::checked` derives a net for every via before cuts are filled.
    let net = nets
        .get(via.name.as_str())
        .unwrap_or_else(|| panic!("via {} has no net", ledare_literals::quoted(&via.name)));
    let r = given.at(single)?;
    if landings.contains(via.name.as_str())
        && !given
            .base_on(&via.bottom)
            .iter()
            .any(|s| s.net == *net && s.rect.overlaps(&r))
    {
        return Ok(None);
    }
    // Resolve active per-layer pin windows and exact checked-site regions
    // independently for each conductor layer of the cut. A direct terminal
    // landing always constrains its layer; an `access()` landing constrains
    // its layer only when the landing cut stands inside that source site, so
    // an escaped same-layer access never clips a direct landing's usable site.
    let active_clamps = |layer: &str| -> Vec<&SiteClamp> {
        let mut out = Vec::new();
        let Some(landing) = pin_landings.get(&(via.name.clone(), layer.to_string())) else {
            return out;
        };
        if let Some(direct) = &landing.direct {
            out.push(direct);
        }
        for acc in &landing.access {
            let inside = match &acc.region {
                Some(reg) => reg.overlaps_interior_rect(&r),
                None => acc.window.as_ref().is_some_and(|w| w.rect.overlaps(&r)),
            };
            if inside {
                out.push(acc);
            }
        }
        out
    };
    let landed = |layer: &str| -> Result<Vec<Rect>, Error> {
        let mut routes = Vec::new();
        for &k in given.routed_on(layer) {
            if given.footprints[k].net == *net {
                routes.push(given.at(k)?);
            }
        }
        let clamps = active_clamps(layer);
        let native = given
            .base_on(layer)
            .iter()
            .filter(|s| {
                s.net == *net
                    && (s.rect.overlaps(&r)
                        || clamps.iter().any(|c| {
                            c.region
                                .as_ref()
                                .is_some_and(|reg| reg.overlaps_interior_rect(&s.rect))
                        }))
            })
            .map(|s| s.rect);
        let found: BTreeSet<Rect> = routes
            .into_iter()
            .filter(|d| d.overlaps(&r))
            .chain(native)
            .collect();
        Ok(found.into_iter().collect())
    };
    // The figures of the via's first cut by conductor, 0 where `around`
    // gives none, the last given of each, as a later entry of a mapping
    // replaces an earlier one.
    let figure = |layer: &str| -> i64 {
        around
            .get(via.name.as_str())
            .and_then(|cuts| cuts.iter().rev().find(|(name, _)| *name == cut.name))
            .and_then(|(_, figures)| figures.iter().rev().find(|(l, _)| l == layer))
            .map_or(0, |&(_, figure)| figure)
    };
    let least = (
        tech.snap_up(figure(&via.bottom))?,
        tech.snap_up(figure(&cut.above))?,
    );
    let mut below = sides_and_ends(tech, &via.bottom, &cut.name)?;
    let mut above = sides_and_ends(tech, &cut.above, &cut.name)?;
    let (mut lows, mut highs) = (landed(&via.bottom)?, landed(&cut.above)?);
    // At each pin that holds the via on a conductor layer, clip metal on that
    // layer to every active site region (or window) so every cut and its
    // enclosure stands within every active site independently.
    let mut site_regions: Vec<(String, physical_interface::Region)> = Vec::new();
    for (layer, shapes) in [(&via.bottom, &mut lows), (&cut.above, &mut highs)] {
        for clamp in active_clamps(layer) {
            if let Some(reg) = &clamp.region {
                *shapes = within_region(shapes, reg);
                site_regions.push((layer.clone(), reg.clone()));
            } else if let Some(window) = &clamp.window {
                *shapes = within(shapes, &window.rect);
            }
        }
    }
    if least.0 != 0 {
        below = (below.0.max(least.0), below.1.max(least.0));
        lows = on_line(&lows, &r, least.0);
    }
    if least.1 != 0 {
        above = (above.0.max(least.1), above.1.max(least.1));
        highs = on_line(&highs, &r, least.1);
    }
    Ok(Some(Contact {
        single,
        cut,
        rect: r,
        net: net.clone(),
        lows,
        highs,
        enclosures: Enclosures { below, above },
        around: least,
        layers: (via.bottom.clone(), cut.above.clone()),
        site_regions,
    }))
}

/// How far `layer` must enclose `cut`, on its sides and its ends.
fn sides_and_ends(tech: &Tech, layer: &str, cut: &str) -> Result<(i64, i64), Error> {
    let enclosure = tech.enclosure(layer, cut)?;
    Ok((enclosure.sides, enclosure.ends))
}

/// `shapes` cut to `window`, those outside it gone, sorted and each once,
/// as [`share`] searches them: a cut can bring two to one edge in another
/// order, or make two one.
fn within(shapes: &[Rect], window: &Rect) -> Vec<Rect> {
    let found: BTreeSet<Rect> = shapes
        .iter()
        .filter_map(|shape| {
            Rect::checked(
                shape.x0.max(window.x0),
                shape.y0.max(window.y0),
                shape.x1.min(window.x1),
                shape.y1.min(window.y1),
            )
            .ok()
        })
        .collect();
    found.into_iter().collect()
}

/// `shapes` clipped to exact rectilinear `site_region`, returned as the
/// deterministic maximal rectangles of `(union of shapes) ∩ site_region`.
fn within_region(shapes: &[Rect], site_region: &physical_interface::Region) -> Vec<Rect> {
    let valid: Vec<Rect> = shapes
        .iter()
        .copied()
        .filter(|r| r.x0 < r.x1 && r.y0 < r.y1)
        .collect();
    if valid.is_empty() || site_region.is_empty() {
        return Vec::new();
    }
    let union = physical_interface::Region::from_rects(valid).expect("valid non-empty rectangles");
    let clipped = union.intersect(site_region);
    let found: BTreeSet<Rect> = clipped.maximal_rectangles().into_iter().collect();
    found.into_iter().collect()
}

/// Checks that a placed cut of `size` at `(x, y)` lies strictly inside `region`
/// and admits a valid `(sides, ends)` or `(ends, sides)` enclosure inside
/// `region`.
fn cut_enclosed_in_region(
    region: &physical_interface::Region,
    (x, y): (i128, i128),
    size: i64,
    enclosure: (i64, i64),
) -> bool {
    let size = i128::from(size);
    let (sides, ends) = (i128::from(enclosure.0), i128::from(enclosure.1));
    let make = |ex: i128, ey: i128| -> Option<Rect> {
        let x0 = i64::try_from(x - ex).ok()?;
        let y0 = i64::try_from(y - ey).ok()?;
        let x1 = i64::try_from(x + size + ex).ok()?;
        let y1 = i64::try_from(y + size + ey).ok()?;
        Rect::checked(x0, y0, x1, y1).ok()
    };
    let Some(cut_rect) = make(0, 0) else {
        return false;
    };
    if !region.contains_rect(&cut_rect) {
        return false;
    }
    [(sides, ends), (ends, sides)]
        .into_iter()
        .any(|(ex, ey)| make(ex, ey).is_some_and(|r| region.contains_rect(&r)))
}

/// Whether `a` and `b`, each sorted, share a rectangle.
fn share(a: &[Rect], b: &[Rect]) -> bool {
    a.iter().any(|r| b.binary_search(r).is_ok())
}

/// The cuts of each of `contacts` where two or more fit, by its place in
/// `contacts`: within its shapes below and above, each the cut layer's
/// space from every other cut, and on its side of the line halfway between
/// it and the contacts that share its shapes; refused where a pitch below 0
/// leaves nothing of the shapes grown by it, as `cut_room::places` refuses
/// cuts at a pitch that isn't positive.
fn fitting_cuts(given: &Given<'_>, contacts: &[Contact<'_>]) -> Result<Filled, Error> {
    let tech = given.tech;
    let mut filled = Filled::new();
    for (i, c) in contacts.iter().enumerate() {
        if c.lows.is_empty() || c.highs.is_empty() {
            continue;
        }
        let (size, space) = (c.cut.size_nm, c.cut.space_nm);
        // The shapes grown by the pitch: refused where a pitch below 0
        // leaves nothing of them, as the cuts would stand on each other.
        let pitch = i128::from(size) + i128::from(space);
        let box_ = bounding(c.lows.iter().chain(&c.highs));
        if box_.width().min(box_.height()) + 2 * pitch <= 0 {
            return Err(Error::Layout(
                cut_room::Refused::Pitch {
                    size: size.into(),
                    space: space.into(),
                }
                .to_string(),
            ));
        }
        let near = box_.grown(pitch);
        let overlaps = |d: &Rect| {
            i128::from(d.x0) < near.x1
                && near.x0 < i128::from(d.x1)
                && i128::from(d.y0) < near.y1
                && near.y0 < i128::from(d.y1)
        };
        let mut others: Vec<Rect> = given.base_on(&c.cut.name).iter().map(|s| s.rect).collect();
        others.extend(
            given
                .kept_off
                .get(&c.cut.name)
                .into_iter()
                .flatten()
                .copied(),
        );
        for &k in given.routed_on(&c.cut.name) {
            if k != c.single {
                others.push(given.at(k)?);
            }
        }
        others.retain(|d| overlaps(d));
        let sharing: Vec<Rect> = contacts
            .iter()
            .enumerate()
            .filter(|&(k, o)| {
                k != i
                    && o.net == c.net
                    && o.cut.name == c.cut.name
                    && share(&o.lows, &c.lows)
                    && share(&o.highs, &c.highs)
            })
            .map(|(_, o)| o.rect)
            .collect();
        let bounds = halfway(tech, &c.rect, &sharing, size, space)?;
        let mut found = cut_room::places(
            &c.lows,
            &c.highs,
            &others,
            size,
            space,
            &c.enclosures,
            tech.grid(),
            &c.rect,
            bounds,
            c.cut.array_space_nm,
            c.cut.array_cuts.into(),
        )
        .map_err(|error| Error::Layout(error.to_string()))?;
        for (site_layer, region) in &c.site_regions {
            let enclosure = if *site_layer == c.layers.0 {
                c.enclosures.below
            } else {
                c.enclosures.above
            };
            found.retain(|&place| cut_enclosed_in_region(region, place, size, enclosure));
        }
        if found.len() >= 2 {
            let size = i128::from(size);
            filled.insert(
                i,
                found
                    .iter()
                    .map(|&(x, y)| (x, y, x + size, y + size))
                    .collect(),
            );
        }
    }
    Ok(filled)
}

/// The least rectangle that holds every one of `rects`, exact, in i128;
/// panics on none, in the words of geometry.py's `Rect.bounding`.
fn bounding<'r>(rects: impl Iterator<Item = &'r Rect>) -> Region {
    let mut found: Option<Region> = None;
    for r in rects {
        let r = Region::of(r);
        found = Some(match found {
            None => r,
            Some(f) => Region {
                x0: f.x0.min(r.x0),
                y0: f.y0.min(r.y0),
                x1: f.x1.max(r.x1),
                y1: f.y1.max(r.y1),
            },
        });
    }
    found.unwrap_or_else(|| panic!("no rectangles to bound"))
}

/// The contacts of `filled` whose cuts stand nearer another's than the
/// space, which both keep one cut, as neither comes first.
fn clashing(contacts: &[Contact<'_>], filled: &Filled) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    let keys: Vec<usize> = filled.keys().copied().collect();
    for (k, &i) in keys.iter().enumerate() {
        for &j in &keys[k + 1..] {
            let (a, b) = (&contacts[i], &contacts[j]);
            if a.cut.name != b.cut.name {
                continue;
            }
            let near = filled[&i].iter().any(|&(x0, y0, _, _)| {
                filled[&j]
                    .iter()
                    .any(|q| !cut_room::clear_exact((x0, y0), &[*q], a.cut.size_nm, a.cut.space_nm))
            });
            if near {
                found.extend([i, j]);
            }
        }
    }
    found
}

/// What `contact_cuts` draws of the footprints with the cuts of `filled`
/// and the matched metal of `metal`: each contact's one cut replaced by its
/// cuts, where the solve placed them, as footprints of its via; the metal
/// that encloses each matched contact's cuts, as footprints of its via; and
/// the joins of that metal to its net's (`joined`).
fn drawing(
    given: &Given<'_>,
    contacts: &[Contact<'_>],
    filled: &Filled,
    metal: &Metal,
) -> Result<Vec<Footprint>, Error> {
    let footprints = given.footprints;
    let placed: HashMap<usize, &Vec<Edges>> = filled
        .iter()
        .map(|(&i, cuts)| (contacts[i].single, cuts))
        .collect();
    let mut out = Vec::new();
    for (k, f) in footprints.iter().enumerate() {
        match placed.get(&k) {
            Some(cuts) => out.extend(cuts.iter().map(|&(x0, y0, x1, y1)| Footprint {
                x0: Expr::new("$zero", x0),
                y0: Expr::new("$zero", y0),
                x1: Expr::new("$zero", x1),
                y1: Expr::new("$zero", y1),
                ..f.clone()
            })),
            None => out.push(f.clone()),
        }
    }
    let added: Vec<Footprint> = metal
        .iter()
        .flat_map(|(&i, shapes)| {
            let owner = &footprints[contacts[i].single].owner;
            shapes.iter().map(move |shape| fixed(owner, shape))
        })
        .collect();
    out.extend(added.iter().cloned());
    let shapes: Vec<Shape> = added
        .iter()
        .map(|f| given.shape_of(f))
        .collect::<Result<_, _>>()?;
    let joins = joined(given, &shapes, &out)?;
    out.extend(joins);
    Ok(out)
}

/// `shape` as a footprint of `owner` that the solve doesn't move: each edge
/// `$zero` plus its own, joining nothing.
fn fixed(owner: &str, shape: &Shape) -> Footprint {
    let r = shape.rect;
    Footprint {
        owner: owner.into(),
        layer: shape.layer.clone(),
        net: shape.net.clone(),
        x0: Expr::new("$zero", r.x0.into()),
        y0: Expr::new("$zero", r.y0.into()),
        x1: Expr::new("$zero", r.x1.into()),
        y1: Expr::new("$zero", r.y1.into()),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// The square of the distance between the centres of `a` and `b`, doubled,
/// exact.
fn squared_distance(a: &Edges, b: &Rect) -> cut_room::Squared {
    let (x0, y0, x1, y1) = *a;
    cut_room::squared(
        (x0 + x1, y0 + y1),
        (
            i128::from(b.x0) + i128::from(b.x1),
            i128::from(b.y0) + i128::from(b.y1),
        ),
    )
}

/// Contact `i`'s cuts of `filled` without those furthest from its one cut,
/// those as far alike, its metal around those left, and without the contact
/// where one cut is left.
fn shrink(contact: &Contact<'_>, i: usize, filled: &mut Filled, metal: &mut Metal) {
    let cuts = &filled[&i];
    let furthest = cuts
        .iter()
        .map(|q| squared_distance(q, &contact.rect))
        .max()
        .expect("a contact's cuts");
    let kept: Vec<Edges> = cuts
        .iter()
        .filter(|q| squared_distance(q, &contact.rect) < furthest)
        .copied()
        .collect();
    if kept.len() < 2 {
        filled.remove(&i);
        metal.remove(&i);
        return;
    }
    if metal.contains_key(&i) {
        metal.insert(i, enclosing(contact, &kept));
    }
    filled.insert(i, kept);
}

/// A mirror group's vias whose first cuts `contact_cuts` holds to one count
/// (`thinned_together`): its contacts, by their places among the contacts,
/// and whether another of its vias keeps its one cut, a landing on no
/// native metal of its net, which `contact` leaves out. A via whose cuts on
/// that layer are the solve's room of two isn't counted, as the fill leaves
/// those.
struct Mirrored {
    contacts: Vec<usize>,
    single: bool,
}

/// The groups of `graph`'s vias that its correspondences pair,
/// transitively (`via_choices::mirror_groups`), each with two vias or more
/// that count (`Mirrored`): the contacts at `places`, by their vias' names,
/// and the vias of `singles`, which keep their one cut. In the graph's
/// order, which nothing reads, as each group is thinned apart from the
/// others.
fn mirrored(
    graph: &Graph,
    places: &HashMap<&str, usize>,
    singles: &BTreeSet<&str>,
) -> Vec<Mirrored> {
    let vias: Vec<String> = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.kind {
            Some(Kind::Via(via)) => Some(via.name.clone()),
            _ => None,
        })
        .collect();
    let mut groups: Ordered<String, (Vec<usize>, usize)> = Ordered::new();
    for (via, group) in via_choices::mirror_groups(graph, &vias).iter() {
        let (contacts, others) = groups.setdefault(group.clone(), || (Vec::new(), 0));
        if let Some(&i) = places.get(via.as_str()) {
            contacts.push(i);
        } else if singles.contains(via.as_str()) {
            *others += 1;
        }
    }
    groups
        .iter()
        .filter(|(_, (contacts, others))| !contacts.is_empty() && contacts.len() + others >= 2)
        .map(|(_, (contacts, others))| Mirrored {
            contacts: contacts.clone(),
            single: *others > 0,
        })
        .collect()
}

/// `filled` with each group of `together` held to one count: while one of
/// its vias keeps more cuts than another, a contact of one cut's room
/// counting as one where `filled` has no cuts for it, each of those that
/// keep more loses its furthest cuts from its one cut, those as far alike,
/// and its metal follows (`shrink`). Each pass takes one cut at least from
/// a via, so it ends, at one cut each where nothing else holds. Mirror
/// images whose cuts were mirror images lose mirror images, as each loses
/// by its distance from its own one cut, which the solve stood at its
/// image's.
fn thinned_together(
    together: &[Mirrored],
    contacts: &[Contact<'_>],
    filled: &mut Filled,
    metal: &mut Metal,
) {
    let count = |filled: &Filled, i: usize| filled.get(&i).map_or(1, Vec::len);
    for group in together {
        loop {
            let least = if group.single {
                1
            } else {
                group
                    .contacts
                    .iter()
                    .map(|&i| count(filled, i))
                    .min()
                    .expect("a group's contact")
            };
            let over: Vec<usize> = group
                .contacts
                .iter()
                .copied()
                .filter(|&i| count(filled, i) > least)
                .collect();
            if over.is_empty() {
                break;
            }
            for i in over {
                shrink(&contacts[i], i, filled, metal);
            }
        }
    }
}

/// `shapes`, each narrower across than `cut` and `least` each side made
/// exactly that wide about `cut`'s middle there, so that the cuts placed
/// within it by `least` stand on `cut`'s line: what a matched via's cuts
/// may fill, the metal around them drawn where it isn't. Each edge is
/// within 64 bits: the one cut stands within its via's pads, which are
/// drawn by `least` on this layer and which the proof holds within the
/// decks' 32 bits before the cuts are filled (the crate `proofs`'
/// `corners`). No replacement can empty a shape, even with `least` below
/// zero: the one cut is square, so either positive span is replaced only
/// by a strictly larger `need`.
fn on_line(shapes: &[Rect], cut: &Rect, least: i64) -> Vec<Rect> {
    let wide = i128::from;
    let need = wide(cut.x1) - wide(cut.x0) + 2 * wide(least);
    let edge = |v: i128| i64::try_from(v).expect("a matched cut's line within 64 bits");
    let mut out = BTreeSet::new();
    for r in shapes {
        let (mut x0, mut y0, mut x1, mut y1) = (r.x0, r.y0, r.x1, r.y1);
        if wide(r.x1) - wide(r.x0) < need {
            (x0, x1) = (
                edge(wide(cut.x0) - wide(least)),
                edge(wide(cut.x1) + wide(least)),
            );
        }
        if wide(r.y1) - wide(r.y0) < need {
            (y0, y1) = (
                edge(wide(cut.y0) - wide(least)),
                edge(wide(cut.y1) + wide(least)),
            );
        }
        out.insert(Rect::checked(x0, y0, x1, y1).unwrap_or_else(|e| panic!("{e}")));
    }
    out.into_iter().collect()
}

/// The metal that encloses each matched contact's cuts of `filled` by the
/// PDK's figure, on each layer, where it keeps from every other net's shape
/// the space that the proof holds between them (`space`); else `filled`
/// with the cuts furthest from its one cut dropped, those as far alike,
/// until it does, and without the contact where one cut is left.
fn matched_metal(
    given: &Given<'_>,
    contacts: &[Contact<'_>],
    filled: &mut Filled,
    spaced: Option<&Asked>,
) -> Result<Metal, Error> {
    let mut metal = Metal::new();
    let keys: Vec<usize> = filled.keys().copied().collect();
    for i in keys {
        let c = &contacts[i];
        if c.around == (0, 0) {
            continue;
        }
        let mut cuts = filled[&i].clone();
        let mut drawn = Vec::new();
        while cuts.len() >= 2 {
            drawn = enclosing(c, &cuts);
            let mut keeps = true;
            for shape in &drawn {
                if c.site_regions.iter().any(|(site_layer, region)| {
                    shape.layer == *site_layer && !region.contains_rect(&shape.rect)
                }) {
                    keeps = false;
                    break;
                }
                if !keeps_space(given, shape, spaced)? {
                    keeps = false;
                    break;
                }
            }
            if keeps {
                break;
            }
            let furthest = cuts
                .iter()
                .map(|q| squared_distance(q, &c.rect))
                .max()
                .expect("a contact's cuts");
            cuts.retain(|q| squared_distance(q, &c.rect) < furthest);
        }
        if cuts.len() < 2 {
            filled.remove(&i);
            continue;
        }
        filled.insert(i, cuts);
        metal.insert(i, drawn);
    }
    Ok(metal)
}

/// The metal that encloses a matched `contact`'s `cuts` and its one cut by
/// the PDK's figure, on each layer that it gives one. Each edge is within
/// 64 bits, as the cuts stand within its shapes on a layer whose figure
/// isn't 0, which encloses them by it at least, and those are its net's
/// metal on its pads' layer, which the proof holds within the decks' 32
/// bits, or its one cut's line (`on_line`). Panics where a figure below 0
/// empties it, as no rectangle is empty.
fn enclosing(contact: &Contact<'_>, cuts: &[Edges]) -> Vec<Shape> {
    let r = &contact.rect;
    let (mut x0, mut y0, mut x1, mut y1) = (
        i128::from(r.x0),
        i128::from(r.y0),
        i128::from(r.x1),
        i128::from(r.y1),
    );
    for &(a, b, c, d) in cuts {
        (x0, y0, x1, y1) = (x0.min(a), y0.min(b), x1.max(c), y1.max(d));
    }
    let edge = |v: i128| i64::try_from(v).expect("a matched via's metal within 64 bits");
    let mut found = Vec::new();
    for (layer, least) in [
        (&contact.layers.0, contact.around.0),
        (&contact.layers.1, contact.around.1),
    ] {
        if least == 0 {
            continue;
        }
        let least = i128::from(least);
        let rect = Rect::checked(
            edge(x0 - least),
            edge(y0 - least),
            edge(x1 + least),
            edge(y1 + least),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        found.push(Shape::new(layer, rect, &contact.net));
    }
    found
}

/// Whether `shape` keeps the space that the proof holds between their nets'
/// shapes (`space`) from every shape of another net on its layer, drawn
/// before the lowering or by it.
fn keeps_space(given: &Given<'_>, shape: &Shape, spaced: Option<&Asked>) -> Result<bool, Error> {
    let layer = shape.layer.as_str();
    let mut others: Vec<(&str, Rect)> = given
        .base_on(layer)
        .iter()
        .filter(|s| s.net != shape.net)
        .map(|s| (s.net.as_str(), s.rect))
        .collect();
    for &k in given.routed_on(layer) {
        let f = &given.footprints[k];
        if f.net != shape.net {
            others.push((f.net.as_str(), given.at(k)?));
        }
    }
    for (net, other) in others {
        if gap(&shape.rect, &other) < i128::from(space(given.tech, spaced, shape, net, &other)?) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The space that the separation proof holds between `shape` and a shape of
/// `net` at `other` on its layer: the layer's, or the wide metal's, or what
/// a spacing statement asks between the two nets, or the layout's drawn
/// space between two nets where no `allow_min_space` statement covers them
/// (`spacings::asked`), the largest. The other shape's width past the 64
/// bits in which the rules take it, as a shape of a net that the routing
/// doesn't draw there may be, is refused before they take it
/// (`placing::wide_space`).
fn space(
    tech: &Tech,
    spaced: Option<&Asked>,
    shape: &Shape,
    net: &str,
    other: &Rect,
) -> Result<i64, Error> {
    let layer = shape.layer.as_str();
    let narrowest = |r: &Rect| {
        let (w, h) = (
            i128::from(r.x1) - i128::from(r.x0),
            i128::from(r.y1) - i128::from(r.y0),
        );
        w.min(h)
    };
    let own = tech.space(layer, None)?;
    let theirs = placing::wide_space(
        tech,
        layer,
        narrowest(other),
        &format!(
            "the space of {}'s matched {layer} from {net}'s {other}",
            shape.net
        ),
    )?;
    // The matched metal, within the decks' 32 bits (`enclosing`).
    let mine = tech.wide_space(layer, shape.rect.width().min(shape.rect.height()))?;
    Ok(own
        .max(theirs)
        .max(mine)
        .max(asked(spaced, layer, &shape.net, net)))
}

/// How far apart `a` and `b` stand, along x or along y, whichever is
/// further: 0 where they touch or overlap, exact.
fn gap(a: &Rect, b: &Rect) -> i128 {
    let w = i128::from;
    0.max(w(b.x0) - w(a.x1))
        .max(w(a.x0) - w(b.x1))
        .max(w(b.y0) - w(a.y1))
        .max(w(a.y0) - w(b.y1))
}

/// The matched contacts whose metal stands nearer another net's than the
/// space that the proof holds between them (`space`), which both keep one
/// cut, as neither comes first.
fn apart(
    tech: &Tech,
    contacts: &[Contact<'_>],
    metal: &Metal,
    spaced: Option<&Asked>,
) -> Result<BTreeSet<usize>, Error> {
    let mut found = BTreeSet::new();
    let keys: Vec<usize> = metal.keys().copied().collect();
    for (k, &i) in keys.iter().enumerate() {
        for &j in &keys[k + 1..] {
            if contacts[i].net == contacts[j].net {
                continue;
            }
            let mut near = false;
            'pairs: for a in &metal[&i] {
                for b in &metal[&j] {
                    if a.layer == b.layer
                        && gap(&a.rect, &b.rect)
                            < i128::from(space(tech, spaced, a, &b.net, &b.rect)?)
                    {
                        near = true;
                        break 'pairs;
                    }
                }
            }
            if near {
                found.extend([i, j]);
            }
        }
    }
    Ok(found)
}

/// The metal of `shape`'s net on its layer, drawn before the lowering or by
/// it (`footprints`, where the solve put them).
fn own_net<'f>(
    given: &Given<'_>,
    shape: &Shape,
    footprints: impl Iterator<Item = &'f Footprint>,
) -> Result<Vec<Rect>, Error> {
    let mut found: Vec<Rect> = given
        .base_on(&shape.layer)
        .iter()
        .filter(|s| s.net == shape.net)
        .map(|s| s.rect)
        .collect();
    for f in footprints {
        if f.layer == shape.layer && f.net == shape.net {
            found.push(given.shape_of(f)?.rect);
        }
    }
    Ok(found)
}

/// The matched contacts beside whose metal (`metal`) the metal of its net,
/// drawn before the lowering, by it or another contact's, would leave a gap
/// that `joined` doesn't close: one whose common extent across is under the
/// layer's least width, which no join as narrow closes, or one between a
/// join and metal of the net, which isn't joined in turn.
fn unjoined(given: &Given<'_>, metal: &Metal) -> Result<BTreeSet<usize>, Error> {
    let mut refused = BTreeSet::new();
    for (&i, shapes) in metal {
        for shape in shapes {
            let routed = given
                .routed_on(&shape.layer)
                .iter()
                .map(|&k| &given.footprints[k]);
            let mut others = own_net(given, shape, routed)?;
            for (&j, more) in metal {
                if j == i {
                    continue;
                }
                others.extend(
                    more.iter()
                        .filter(|m| m.layer == shape.layer && m.net == shape.net)
                        .map(|m| m.rect),
                );
            }
            let (bridges, narrow) = bridges(given.tech, shape, &others)?;
            let mut all = vec![shape.rect];
            all.extend(&others);
            if narrow || beside(given.tech, &shape.layer, &bridges, &all)? {
                refused.insert(i);
            }
        }
    }
    Ok(refused)
}

/// The metal that joins `shape` to each of `mine`, metal of its net on its
/// layer, that faces it along x or along y across a gap under the layer's
/// space, or the wide metal's, which that metal doesn't cover already: the
/// gap, within their common extent across it; and whether one of them would
/// be narrower across than the layer's least width, a width violation,
/// which none is drawn.
fn bridges(tech: &Tech, shape: &Shape, mine: &[Rect]) -> Result<(Vec<Rect>, bool), Error> {
    let (a, layer) = (shape.rect, shape.layer.as_str());
    let least = tech.width(layer)?;
    let mut found = Vec::new();
    let mut narrow = false;
    for b in mine {
        let Some(facing) = a.facing_gap(b, gap_space(tech, layer, &a, b)?) else {
            continue;
        };
        let near = std::iter::once(&a)
            .chain(mine)
            .filter(|m| m.overlaps(&facing.strip))
            .map(|m| Ok::<Rect, Infallible>(*m));
        if covered(&facing.strip, near).unwrap_or_else(|e| match e {}) {
            continue;
        }
        if facing.across < least {
            narrow = true;
        } else {
            found.push(facing.strip);
        }
    }
    Ok((found, narrow))
}

/// The space that `a` and `b` on `layer` keep, the layer's or, where either
/// is wide metal, the wide metal's. Both are of a matched via's net on its
/// pads' layer, or joins between them, which the proof holds within the
/// decks' 32 bits.
fn gap_space(tech: &Tech, layer: &str, a: &Rect, b: &Rect) -> Result<i64, Error> {
    Ok(tech
        .space(layer, None)?
        .max(tech.wide_space(layer, a.width().min(a.height()))?)
        .max(tech.wide_space(layer, b.width().min(b.height()))?))
}

/// Whether one of `bridges` faces one of `metal`, of its net on `layer`,
/// across a gap under the space that neither covers.
fn beside(tech: &Tech, layer: &str, bridges: &[Rect], metal: &[Rect]) -> Result<bool, Error> {
    let drawn: Vec<Rect> = metal.iter().chain(bridges).copied().collect();
    for bridge in bridges {
        for other in metal {
            let Some(facing) = bridge.facing_gap(other, gap_space(tech, layer, bridge, other)?)
            else {
                continue;
            };
            let near = drawn
                .iter()
                .filter(|d| d.overlaps(&facing.strip))
                .map(|d| Ok::<Rect, Infallible>(*d));
            if !covered(&facing.strip, near).unwrap_or_else(|e| match e {}) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Metal that joins each of `added` to every shape of its net on its layer
/// that stands nearer it than the layer's space, or the wide metal's, along
/// x or along y, across what they share of the other axis, where the net's
/// metal doesn't cover that gap already and it is at least the layer's
/// least width (`bridges`), by layer and rectangle: a notch that DRC would
/// find, which nothing of another net can stand in.
fn joined(
    given: &Given<'_>,
    added: &[Shape],
    footprints: &[Footprint],
) -> Result<Vec<Footprint>, Error> {
    let mut joins: BTreeMap<(String, Rect), Footprint> = BTreeMap::new();
    for shape in added {
        let mine = own_net(given, shape, footprints.iter())?;
        let (found, _) = bridges(given.tech, shape, &mine)?;
        for bridge in found {
            let join = Shape::new(&shape.layer, bridge, &shape.net);
            joins.insert((shape.layer.clone(), bridge), fixed("$matched_join", &join));
        }
    }
    Ok(joins.into_values().collect())
}

/// Where the corners of the cuts of a contact's via whose one cut is `rect`
/// may stand, on its side of the line halfway between it and each of
/// `sharing`, the one cuts of the contacts' vias that share its shapes,
/// along the axis on which they stand further apart (x where equal), less
/// half the layer's `space`, so that two vias' cuts keep it across the
/// line; rounded away from the line to the grid. None without `sharing`.
/// The rules snap each bound as an i64, whose 64 bits no request's bound
/// passes: each one cut stands on its via's point, the middle of the via's
/// pads, which the proof holds within the decks' 32 bits before the cuts
/// are filled (`proofs::lacks`' cornered metal, of every routed conductor
/// of a named net, and the reading names each via's), so each bound is
/// within 2^31 of a quarter of the space, which 64 bits hold; past them it
/// would be the rules' error (`tech::Error::Overflow`).
fn halfway(
    tech: &Tech,
    rect: &Rect,
    sharing: &[Rect],
    size: i64,
    space: i64,
) -> Result<Option<Range>, Error> {
    if sharing.is_empty() {
        return Ok(None);
    }
    let snap_down = |v: i128| -> Result<i128, Error> {
        let v = i64::try_from(v).map_err(|_| tech::Error::Overflow)?;
        Ok(tech.snap_down(v)?.into())
    };
    let snap_up = |v: i128| -> Result<i128, Error> {
        let v = i64::try_from(v).map_err(|_| tech::Error::Overflow)?;
        Ok(tech.snap_up(v)?.into())
    };
    // Far beyond any layout, on the grid, as `cut_room::places` asks.
    let big = snap_down(1 << 60)?;
    let (mut x0, mut y0, mut x1, mut y1) = (-big, -big, big, big);
    let wide = |v: i64| i128::from(v);
    let (size, space) = (wide(size), wide(space));
    for o in sharing {
        let dx = (wide(o.x0) + wide(o.x1) - wide(rect.x0) - wide(rect.x1)).abs();
        let dy = (wide(o.y0) + wide(o.y1) - wide(rect.y0) - wide(rect.y1)).abs();
        if dx >= dy {
            // Four times the line, from the two cuts' edges.
            let line = wide(rect.x0) + wide(rect.x1) + wide(o.x0) + wide(o.x1);
            if o.x0 > rect.x0 {
                x1 = x1.min(snap_down(floor_div_wide(line - 2 * space, 4))? - size);
            } else {
                x0 = x0.max(snap_up(-floor_div_wide(-line - 2 * space, 4))?);
            }
        } else {
            let line = wide(rect.y0) + wide(rect.y1) + wide(o.y0) + wide(o.y1);
            if o.y0 > rect.y0 {
                y1 = y1.min(snap_down(floor_div_wide(line - 2 * space, 4))? - size);
            } else {
                y0 = y0.max(snap_up(-floor_div_wide(-line - 2 * space, 4))?);
            }
        }
    }
    Ok(Some((x0, y0, x1, y1)))
}

/// The shields that the layout states, as their check reads them
/// (`unshielded_columns`) on the shapes drawn before the lowering and by
/// it: what `contact_cuts` draws may add no problem to what that check
/// finds without it, which it reads once, where the shields are stated. As
/// what it draws is never a shield's landing, every shape of a shield's net
/// is taken as landed.
struct Shields<'a> {
    tech: &'a Tech,
    shields: &'a [Shielded],
    base: &'a [Shape],
    footprints: &'a [Footprint],
    coordinates: &'a Coordinates,
    found: Option<BTreeSet<String>>,
}

impl Shields<'_> {
    /// What the shields' check finds with `drawing` drawn, every shape of a
    /// shield's net landed.
    fn check(&self, drawing: &[Footprint]) -> Result<BTreeSet<String>, Error> {
        let drawn: Vec<Shape> = drawing
            .iter()
            .map(|f| f.shape(self.coordinates).map_err(Error::Layout))
            .collect::<Result<_, _>>()?;
        let shapes: Vec<spacing::Shape<'_>> = self
            .base
            .iter()
            .chain(&drawn)
            .map(|s| spacing::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let by: BTreeSet<&str> = self.shields.iter().map(|s| s.by.as_str()).collect();
        let pins: Vec<statements::Pin<'_>> = shapes
            .iter()
            .filter(|s| by.contains(s.net))
            .map(|s| statements::Pin {
                net: s.net,
                layer: s.layer,
                rect: s.rect,
            })
            .collect();
        let found = statements::unshielded_columns(self.tech, &shapes, &pins, self.shields)?;
        Ok(found.into_iter().collect())
    }

    /// What the shields' check finds with `drawing` drawn in place of the
    /// footprints that it doesn't find with them (`added`).
    fn added(&mut self, drawing: &[Footprint]) -> Result<BTreeSet<String>, Error> {
        if self.shields.is_empty() {
            return Ok(BTreeSet::new());
        }
        if self.found.is_none() {
            self.found = Some(self.check(self.footprints)?);
        }
        let found = self.check(drawing)?;
        let before = self.found.as_ref().expect("found above");
        Ok(found.difference(before).cloned().collect())
    }
}

#[cfg(test)]
#[path = "cuts_tests.rs"]
mod tests;
