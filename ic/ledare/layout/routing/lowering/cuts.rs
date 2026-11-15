//! The realization's cuts, in Rust (proposals/lowering_in_rust.md, steps 6
//! and 8): cuts.py's first vias above a matched device's metal and how
//! their first cut's conductors enclose it (`matched_vias`), which the
//! assembly reads; and each via's first cut, as many as fit within the
//! shapes that it lands on, after the solve (`contact_cuts`), which the
//! drawing reads, but where a via's first cut is a matched device's, whose
//! metal comes with step 8b. The graph is graph.proto's messages; its
//! mappings keep their order of insertion, as the Python's dicts do
//! (`exact::Ordered`). The cuts that a via's room holds are exact, as the
//! Python's ints are: a cut placed past a shape's edges by an enclosure
//! below 0 may pass 64 bits, which a footprint holds in its offsets until
//! a shape takes them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use cut_room::{Edges, Enclosures, Range};
use devices::primitives::Around;
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node, Via};
use pdk_rust_proto::ledare::Cut;
use placing::{Coordinates, Expr, Footprint, Region};
use request::Request;
use shapes::Shape;
use statements::Shielded;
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

/// Why `contact_cuts` can't draw a via's cuts: a refusal of the request in
/// the lowering's words (a `LayoutError`), as cut_room's of a shape, a cut
/// or bounds off the grid, or of cuts at a pitch that isn't positive; the
/// rules' error; or, where a via's first cut is
/// a matched device's, which a figure of `around` encloses, the port stops
/// (step 8b).
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Rules(tech::Error),
    NotYet,
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<devices::Error> for Error {
    fn from(error: devices::Error) -> Error {
        match error {
            devices::Error::Tech(error) => Error::Rules(error),
            // The Python's own exceptions of the statements' check, a bug's,
            // which the rules don't raise.
            other => panic!("{other}"),
        }
    }
}

/// A contact's via, as `contact_cuts` fills it (`_Contact`): its one cut,
/// by its place among the footprints, of the cut layer `cut`, at `rect`, on
/// its net, and the shapes that the cut lands on, of the conductor below
/// and the conductor above, sorted; how far each must enclose the cuts;
/// and, for the first via above a matched device's metal, how far each
/// must enclose every cut on every side (`around`), else 0.
struct Contact<'t> {
    single: usize,
    cut: &'t Cut,
    rect: Rect,
    net: String,
    lows: Vec<Rect>,
    highs: Vec<Rect>,
    enclosures: Enclosures,
    around: (i64, i64),
}

/// The cuts that `contact_cuts` fills, by contact, in the contacts' order,
/// as the Python's dict keeps them: it inserts them by contact and deletes
/// or replaces them in place.
type Filled = BTreeMap<usize, Vec<Edges>>;

/// `footprints` with each via's first cut, between its bottom layer and
/// the next, as many cuts as fit (`cut_room::places`) within the shapes of
/// its net that its one cut lands on, as the solve placed them at
/// `coordinates`, of each layer (`contact_cuts`): below, the native metal
/// that the rows drew, for a contact's via, an access's landing, which must
/// land on it, and the wires and the via's pad; above, the segment that it
/// joins and the via's pad. Each keeps the layer's space from every cut
/// drawn before the lowering (`base_shapes`) and every one cut that the
/// lowering drew. Where fewer than two fit, or a landing's cut lands on no
/// native metal, its one cut stays where it was. The vias whose cuts the
/// solve chose two are drawn two cuts already, which this leaves. Contacts'
/// vias of one net whose cuts land on one shape below and one above share
/// it, each filling its side of the line halfway between their cuts
/// (`halfway`); two vias' cuts that still come nearer than the space both
/// keep their one cut (`clashing`). The whole drawing keeps the layout's
/// `shields` as the shapes kept them (`Shields`), where the vias without
/// whose cuts their check finds less, or all where none is, lose their
/// furthest cuts until it does. A via whose first cut is a matched
/// device's, a figure of `around`, stops the port (`Error::NotYet`, step
/// 8b).
#[allow(clippy::too_many_arguments)]
pub fn contact_cuts(
    tech: &Tech,
    graph: &Graph,
    nets: &Ordered<String, String>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
    coordinates: &Coordinates,
    around: &Ordered<String, Around>,
    shields: &[Shielded],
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
    let given = Given {
        tech,
        footprints,
        coordinates,
        base: &base,
        routed: &routed,
    };
    let mut contacts = Vec::new();
    for node in &graph.nodes {
        let Some(Kind::Via(via)) = &node.kind else {
            continue;
        };
        if let Some(contact) = contact(&given, via, nets, around, &landings)? {
            // A matched device's first cut, whose metal step 8b brings.
            if contact.around != (0, 0) {
                return Err(Error::NotYet);
            }
            contacts.push(contact);
        }
    }
    let mut filled = fitting_cuts(&given, &contacts)?;
    // Two vias' cuts nearer than the space, which the line halfway between
    // vias that share their shapes keeps apart: both keep their one cut, as
    // neither comes first.
    for n in clashing(&contacts, &filled) {
        filled.remove(&n);
    }
    // The whole drawing keeps the shields as the shapes kept them: else the
    // vias whose cuts the shields' check needs to find more lose their
    // furthest cuts, all of them, as none comes first, until it finds no
    // more.
    let mut shielding = Shields {
        tech,
        shields,
        base: base_shapes,
        footprints,
        coordinates,
        found: None,
    };
    loop {
        let out = drawing(footprints, &contacts, &filled);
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
            let found = shielding.added(&drawing(footprints, &contacts, &without))?;
            // Python's `<` of two sets: a proper subset.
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
            shrink(&contacts[i], i, &mut filled);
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
}

impl Given<'_> {
    /// The footprint at `k` where the solve put it (`at`).
    fn at(&self, k: usize) -> Rect {
        self.footprints[k].shape(self.coordinates).rect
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

/// `via`'s first cut as `contact_cuts` fills it (`_contact`): its one cut,
/// the shapes of its net that it lands on below and above, and how far
/// each must enclose its cuts, by the PDK and by a matched device's figure
/// of `around`; None where it has no one cut of its own, or an access's
/// landing (`landings`) lands on no native metal of its net.
fn contact<'t>(
    given: &Given<'t>,
    via: &Via,
    nets: &Ordered<String, String>,
    around: &Ordered<String, Around>,
    landings: &BTreeSet<&str>,
) -> Result<Option<Contact<'t>>, Error> {
    let tech = given.tech;
    // Python's IndexError where the stack has no cut: the reading refuses a
    // via whose layers aren't ordered.
    let cut = &tech.pdk().layout.cuts[*tech.stack(&via.bottom, &via.top)?.first().expect("a cut")];
    let net = nets
        .get(via.name.as_str())
        .unwrap_or_else(|| panic!("KeyError: {}", python_format::repr(&via.name)));
    let own: Vec<usize> = given
        .routed_on(&cut.name)
        .iter()
        .copied()
        .filter(|&k| given.footprints[k].owner == via.name)
        .collect();
    let [single] = own[..] else {
        return Ok(None);
    };
    let r = given.at(single);
    if landings.contains(via.name.as_str())
        && !given
            .base_on(&via.bottom)
            .iter()
            .any(|s| s.net == *net && s.rect.overlaps(&r))
    {
        return Ok(None);
    }
    let landed = |layer: &str| -> Vec<Rect> {
        let routes = given
            .routed_on(layer)
            .iter()
            .filter(|&&k| given.footprints[k].net == *net)
            .map(|&k| given.at(k));
        let native = given
            .base_on(layer)
            .iter()
            .filter(|s| s.net == *net)
            .map(|s| s.rect);
        let found: BTreeSet<Rect> = routes.chain(native).filter(|d| d.overlaps(&r)).collect();
        found.into_iter().collect()
    };
    // `around.get(via.name, {}).get(cut.name, {})`: the figures of the via's
    // first cut by conductor, the last given of each, as a dict keeps it.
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
    let below = sides_and_ends(tech, &via.bottom, &cut.name)?;
    let above = sides_and_ends(tech, &cut.above, &cut.name)?;
    let (lows, highs) = (landed(&via.bottom), landed(&cut.above));
    Ok(Some(Contact {
        single,
        cut,
        rect: r,
        net: net.clone(),
        lows,
        highs,
        enclosures: Enclosures { below, above },
        around: least,
    }))
}

/// How far `layer` must enclose `cut`, on its sides and its ends
/// (`_sides_and_ends`).
fn sides_and_ends(tech: &Tech, layer: &str, cut: &str) -> Result<(i64, i64), Error> {
    let enclosure = tech.enclosure(layer, cut)?;
    Ok((enclosure.sides, enclosure.ends))
}

/// Whether `a` and `b`, each sorted, share a rectangle (`set(a) & set(b)`).
fn share(a: &[Rect], b: &[Rect]) -> bool {
    a.iter().any(|r| b.binary_search(r).is_ok())
}

/// The cuts of each of `contacts` where two or more fit, by its place in
/// `contacts` (`_fitting_cuts`): within its shapes below and above, each the
/// cut layer's space from every other cut, and on its side of the line
/// halfway between it and the contacts that share its shapes; refused where
/// a pitch below 0 leaves nothing of the shapes grown by it, as
/// `cut_room::places` refuses cuts at a pitch that isn't positive.
fn fitting_cuts(given: &Given<'_>, contacts: &[Contact<'_>]) -> Result<Filled, Error> {
    let tech = given.tech;
    let mut filled = Filled::new();
    for (i, c) in contacts.iter().enumerate() {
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
        let others: Vec<Rect> = given
            .base_on(&c.cut.name)
            .iter()
            .map(|s| s.rect)
            .chain(
                given
                    .routed_on(&c.cut.name)
                    .iter()
                    .filter(|&&k| k != c.single)
                    .map(|&k| given.at(k)),
            )
            .filter(|d| overlaps(d))
            .collect();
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
        let found = cut_room::places(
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

/// The least rectangle that holds every one of `rects` (`Rect.bounding`),
/// exact; Python's ValueError, in its words, of none.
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
/// space, which both keep one cut, as neither comes first (`_clashing`).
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

/// What `contact_cuts` draws of `footprints` with the cuts of `filled`
/// (`_drawing`, `_cuts_drawn`): each contact's one cut replaced by its
/// cuts, where the solve placed them, as footprints of its via.
fn drawing(footprints: &[Footprint], contacts: &[Contact<'_>], filled: &Filled) -> Vec<Footprint> {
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
    out
}

/// The square of the distance between the centres of `a` and `b`, doubled
/// (`_squared_distance`), exact.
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
/// those as far alike, and without the contact where one cut is left
/// (`_shrink`).
fn shrink(contact: &Contact<'_>, i: usize, filled: &mut Filled) {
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
    } else {
        filled.insert(i, kept);
    }
}

/// Where the corners of the cuts of a contact's via whose one cut is `rect`
/// may stand (`_halfway`), on its side of the line halfway between it and
/// each of `sharing`, the one cuts of the contacts' vias that share its
/// shapes, along the axis on which they stand further apart (x where
/// equal), less half the layer's `space`, so that two vias' cuts keep it
/// across the line; rounded away from the line to the grid. None without
/// `sharing`. The rules snap each bound as an i64, as the Python's `_core`
/// does, which no request passes: each one cut stands on its via's point,
/// the middle of the via's pads, which the proof holds within the decks'
/// 32 bits before the cuts are filled (`proofs::lacks`' cornered metal, of
/// every routed conductor of a named net, and the reading names each
/// via's), so each bound is within 2^31 of a quarter of the space, which
/// 64 bits hold; past them it would be the rules' error, as the Python's
/// OverflowError.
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
/// (`_Shields`, `unshielded_columns`) on the shapes drawn before the
/// lowering and by it: what `contact_cuts` draws may add no problem to
/// what that check finds without it, which it reads once, where the
/// shields are stated. As what it draws is never a shield's landing, every
/// shape of a shield's net is taken as landed.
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
    /// shield's net landed (`_check`).
    fn check(&self, drawing: &[Footprint]) -> Result<BTreeSet<String>, Error> {
        let drawn: Vec<Shape> = drawing.iter().map(|f| f.shape(self.coordinates)).collect();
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
