// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A technique, the spacings (decisions/routing.md, "A spacing
//! keeps two sets of nets a whole number of each layer's least spacing
//! ..."): the distance that a spacing asks between two nets' shapes on a
//! layer, the layout's drawn space between them, and the spacings as
//! statements for `finish` to check, each refused where it can't mean
//! anything, in the lowering's own words. The graph is graph.proto's
//! messages; the request's three fields that `check_spacings` reads (the
//! circuit's name, whether the layout is finished, its statements) are its
//! arguments.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::hash::{BuildHasherDefault, Hash, Hasher};

/// A fast non-cryptographic hasher for internal lookup caches whose iteration
/// order is never observed.
#[derive(Default)]
struct FastHasher(u64);

impl FastHasher {
    const MIX: u64 = 0x9E37_79B9_7F4A_7C15;

    #[inline]
    fn fold(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(Self::MIX);
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            let word = u64::from_ne_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]);
            self.fold(word);
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            let word = u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            self.fold(u64::from(word));
            bytes = &bytes[4..];
        }
        if bytes.len() >= 2 {
            let word = u16::from_ne_bytes([bytes[0], bytes[1]]);
            self.fold(u64::from(word));
            bytes = &bytes[2..];
        }
        if let Some(&last) = bytes.first() {
            self.fold(u64::from(last));
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.fold(u64::from(i));
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// Borrowable `(layer, a, b)` lookup key for [`Asked::found`] so cache hits
/// allocate no `String`s.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FoundKey(String, String, String);

trait FoundKeyRef {
    fn triple(&self) -> (&str, &str, &str);
}

impl FoundKeyRef for FoundKey {
    #[inline]
    fn triple(&self) -> (&str, &str, &str) {
        (self.0.as_str(), self.1.as_str(), self.2.as_str())
    }
}

struct FoundRef<'a>(&'a str, &'a str, &'a str);

impl FoundKeyRef for FoundRef<'_> {
    #[inline]
    fn triple(&self) -> (&str, &str, &str) {
        (self.0, self.1, self.2)
    }
}

impl<'a> std::borrow::Borrow<dyn FoundKeyRef + 'a> for FoundKey {
    #[inline]
    fn borrow(&self) -> &(dyn FoundKeyRef + 'a) {
        self
    }
}

impl PartialEq for dyn FoundKeyRef + '_ {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.triple() == other.triple()
    }
}

impl Eq for dyn FoundKeyRef + '_ {}

impl Hash for dyn FoundKeyRef + '_ {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        let (l, a, b) = self.triple();
        l.hash(state);
        a.hash(state);
        b.hash(state);
    }
}

impl Hash for FoundKey {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.as_str().hash(state);
        self.1.as_str().hash(state);
        self.2.as_str().hash(state);
    }
}

use exact::{Ordered, floor_div_wide};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::Graph;
use graph_rust_proto::ledare::routing::Spacing;
use ledare_literals::quoted;
use placing::Footprint;
use python_format::{format_g, true_divide};
use shapes::Shape;
use statements::{
    Relaxation, Spaced, Stated, least_spacing, routed_spacing_problem, spaced, spacing_problem,
};
use tech::{LeastRows, Tech};

/// Why the spacings can't be read: the lowering's own refusal
/// (`LayoutError`), or the rules' (`TechError`).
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

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Layout(message) => f.write_str(message),
            Error::Rules(error) => write!(f, "{error}"),
        }
    }
}

/// The distance that a spacing asks between two nets' shapes on a layer,
/// and the spacing, as a reason names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Least {
    pub distance: i64,
    pub by: String,
}

/// Two nets, as a set of them, sorted, and a layer: the nets either way
/// round key one entry.
pub type Key = (Vec<String>, String);

fn key(a: &str, b: &str, layer: &str) -> Key {
    let nets: BTreeSet<String> = [a.to_string(), b.to_string()].into();
    (nets.into_iter().collect(), layer.to_string())
}

/// Why two nets' shapes stand further apart than the least (`DRAWN`).
pub const DRAWN: &str =
    "Ledare's relaxed space, which least_spaces(...) would let stand at the least";

/// What spacings ask between two nets on a metal (`spaces_asked`), and the
/// space at which the layout draws any two nets' metal apart, its drawn
/// space by metal, where no `least_spaces` statement lets them stand at the
/// least (`Asked`).
#[derive(Clone, Debug, Default)]
pub struct Asked {
    asked: Ordered<Key, Least>,
    pub drawn: Ordered<String, i64>,
    pub least: Vec<Relaxation>,
    /// The nets that shield statements pair, each a net and the net that
    /// shields it, whose rooms of end pads the lowering doesn't keep from
    /// each other (`room_kept`).
    pub shields: Vec<(String, String)>,
    // What `least` finds between two nets on a layer: the proof asks it of
    // millions of pairs.
    found: RefCell<FastMap<FoundKey, Option<Least>>>,
}

impl Asked {
    /// Whether the lowering keeps a room of an end pad of net `a`'s from
    /// net `b`'s shapes (`room_kept`): but where a shield statement pairs
    /// them, which holds the shield's columns as near the net's as the
    /// rules let (decisions/routing.md, "The lowering keeps the
    /// room of the end pad ...").
    pub fn room_kept(&self, a: &str, b: &str) -> bool {
        !self
            .shields
            .iter()
            .any(|(net, by)| (net == a && by == b) || (net == b && by == a))
    }

    /// What a spacing asks between `a` and `b` on `layer`, where one does.
    pub fn get(&self, a: &str, b: &str, layer: &str) -> Option<&Least> {
        if self.asked.is_empty() {
            return None;
        }
        self.asked.get(&key(a, b, layer))
    }

    /// What spacings ask, by the two nets, sorted, and the layer, in the
    /// order in which they first asked it.
    pub fn entries(&self) -> impl Iterator<Item = (&Key, &Least)> {
        self.asked.iter()
    }

    /// How many pairs of nets and layers the spacings ask of.
    pub fn len(&self) -> usize {
        self.asked.len()
    }

    /// Whether it asks nothing and draws nothing apart.
    pub fn is_empty(&self) -> bool {
        self.drawn.is_empty() && self.asked.is_empty()
    }

    /// The space at which the layout draws nets `a`'s and `b`'s shapes
    /// apart on `layer` (`between`).
    pub fn between(&self, tech: &Tech, layer: &str, a: &str, b: &str) -> Result<i64, Error> {
        match self.drawn.get(layer) {
            Some(&drawn)
                if !a.is_empty()
                    && !b.is_empty()
                    && a != b
                    && !self.least.iter().any(|s| s.covers(a, b, layer)) =>
            {
                Ok(drawn)
            }
            _ => Ok(tech.space(layer, None)?),
        }
    }
}

/// What `spacings` ask, by the two nets and the metal (m2 and up), the
/// largest of them, and the layout's drawn space between any two nets on
/// each metal, Ledare's relaxed space on a PDK that gives the figure, but
/// where a `least_spaces` statement lets them stand at the least
/// (`spaces_asked`). The lowering's rules keep no layout's least rows.
/// Refused where a spacing's `times` its layer's least spacing, rounded up
/// to the grid, passes the 64 bits of a layout's lengths, at the first
/// spacing and metal that does, before `least_spacing` snaps it: `times ×
/// space` past `(2^63 − 1) // grid × grid`, the most that the snap holds,
/// on the lowering's rules, whose grid is more than 0 (the passes'
/// `rules`); and before, where the rules would compute a metal's drawn
/// space past them (`relaxed_held`). Each a restriction of the input
/// (decisions/routing.md, "The lowering's requests and its results
/// ... are messages ...").
pub fn spaces_asked(
    tech: &Tech,
    spacings: &[Spacing],
    statements: &[Relaxation],
) -> Result<Asked, Error> {
    let mut found = Asked {
        least: statements.to_vec(),
        ..Asked::default()
    };
    let metals = tech.pdk().layout.metals.clone();
    for layer in &metals {
        relaxed_held(tech, layer)?;
        if let Some(relaxed) = tech.relaxed_space(layer, None, LeastRows::default())? {
            found.drawn.insert(layer.clone(), relaxed);
        }
    }
    for spacing in spacings {
        let by = if spacing.label.is_empty() {
            format!("spacing {}", spacing.name)
        } else {
            spacing.label.clone()
        };
        for layer in metals.iter().skip(1) {
            let space = tech.space(layer, None)?;
            let grid = i128::from(tech.grid());
            let most = floor_div_wide(i128::from(i64::MAX), grid) * grid;
            if i128::from(spacing.times) * i128::from(space) > most {
                return Err(Error::Layout(format!(
                    "spacing {}: times={} times {layer}'s least spacing, {} um, is past the 64 \
                     bits of a layout's lengths",
                    spacing.name,
                    spacing.times,
                    format_g(true_divide(space, 1000))
                )));
            }
            let least = Least {
                distance: least_spacing(tech, layer, spacing.times)?,
                by: by.clone(),
            };
            for a in &spacing.a {
                for b in &spacing.b {
                    let k = key(a, b, layer);
                    if found
                        .asked
                        .get(&k)
                        .is_none_or(|l| l.distance < least.distance)
                    {
                        found.asked.insert(k, least.clone());
                    }
                }
            }
        }
    }
    Ok(found)
}

/// Refuse a metal `layer` whose drawn space, its least spacing increased by
/// the descriptor's `relaxed_space_percent` of it, the increase rounded up
/// to the grid (`Tech::relaxed_space`), the rules would compute past the 64
/// bits of a layout's lengths, where they fail (`tech::Error::Overflow`),
/// before they compute it, under exactly their condition: the percent's
/// hundredths of the space, with the 99 that rounds them up, the increase
/// on the grid or the sum past 64 bits. The rules' own error where they
/// give the metal no space, as they give it first.
fn relaxed_held(tech: &Tech, layer: &str) -> Result<(), Error> {
    let Some(percent) = tech.pdk().layout.relaxed_space_percent else {
        return Ok(());
    };
    let space = tech.space(layer, None)?;
    let grid = i128::from(tech.grid());
    let hundredths = i128::from(space) * i128::from(percent);
    let increase = -floor_div_wide(-floor_div_wide(hundredths + 99, 100), grid) * grid;
    let in_64_bits = |v: i128| i64::try_from(v).is_ok();
    if ![
        hundredths,
        hundredths + 99,
        increase,
        i128::from(space) + increase,
    ]
    .into_iter()
    .all(in_64_bits)
    {
        return Err(Error::Layout(format!(
            "{layer}'s least spacing, {} um, relaxed by {percent}% to Ledare's drawn space, is \
             past the 64 bits of a layout's lengths",
            format_g(true_divide(space, 1000))
        )));
    }
    Ok(())
}

/// What a spacing asks between two shapes: on one layer, of the nets it
/// keeps apart, or the drawn space between two nets where that is more
/// (`least`).
pub fn least(spaced: &Asked, a: &Footprint, b: &Footprint) -> Option<Least> {
    if a.layer != b.layer || spaced.is_empty() {
        return None;
    }
    between(spaced, &a.layer, &a.net, &b.net)
}

/// The distance that [`least`] asks between `a` and `b`, or 0 where it asks
/// nothing, without cloning [`Least::by`].
#[inline]
pub fn least_distance(spaced: &Asked, a: &Footprint, b: &Footprint) -> i64 {
    if a.layer != b.layer {
        return 0;
    }
    between_distance(spaced, &a.layer, &a.net, &b.net)
}

/// How far apart `least` keeps nets `a`'s and `b`'s shapes on `layer`, 0
/// where it asks nothing (`asked`).
pub fn asked(spaced: Option<&Asked>, layer: &str, a: &str, b: &str) -> i64 {
    spaced.map_or(0, |spaced| between_distance(spaced, layer, a, b))
}

/// Looks up `layer`'s drawn space, scanning directly for the usual handful of
/// PDK metals without hashing.
#[inline]
fn drawn_space(spaced: &Asked, layer: &str) -> Option<i64> {
    if spaced.drawn.len() <= 8 {
        spaced
            .drawn
            .iter()
            .find_map(|(k, &v)| (k.as_str() == layer).then_some(v))
    } else {
        spaced.drawn.get(layer).copied()
    }
}

/// What `least` finds between nets `a` and `b` on `layer`, once.
fn between(spaced: &Asked, layer: &str, a: &str, b: &str) -> Option<Least> {
    if spaced.is_empty() {
        return None;
    }
    if spaced.asked.is_empty() && spaced.least.is_empty() {
        if a.is_empty() || b.is_empty() || a == b {
            return None;
        }
        return drawn_space(spaced, layer).map(|distance| Least {
            distance,
            by: DRAWN.into(),
        });
    }
    if spaced.asked.is_empty() && (a.is_empty() || b.is_empty() || a == b) {
        return None;
    }
    if let Some(found) = spaced
        .found
        .borrow()
        .get(&FoundRef(layer, a, b) as &dyn FoundKeyRef)
    {
        return found.clone();
    }
    let found = what(spaced, layer, a, b);
    spaced.found.borrow_mut().insert(
        FoundKey(layer.to_string(), a.to_string(), b.to_string()),
        found.clone(),
    );
    found
}

/// The distance of [`between`], without allocating on cache hits or cloning
/// [`Least::by`].
#[inline]
fn between_distance(spaced: &Asked, layer: &str, a: &str, b: &str) -> i64 {
    if spaced.is_empty() {
        return 0;
    }
    if spaced.asked.is_empty() && spaced.least.is_empty() {
        if a.is_empty() || b.is_empty() || a == b {
            return 0;
        }
        return drawn_space(spaced, layer).unwrap_or(0);
    }
    if spaced.asked.is_empty() && (a.is_empty() || b.is_empty() || a == b) {
        return 0;
    }
    if let Some(found) = spaced
        .found
        .borrow()
        .get(&FoundRef(layer, a, b) as &dyn FoundKeyRef)
    {
        return found.as_ref().map_or(0, |l| l.distance);
    }
    let found = what(spaced, layer, a, b);
    let distance = found.as_ref().map_or(0, |l| l.distance);
    spaced.found.borrow_mut().insert(
        FoundKey(layer.to_string(), a.to_string(), b.to_string()),
        found,
    );
    distance
}

/// What a spacing asks, or the drawn space between two nets where that is
/// more and no `least_spaces` statement covers them.
fn what(spaced: &Asked, layer: &str, a: &str, b: &str) -> Option<Least> {
    let found = spaced.get(a, b, layer).cloned();
    if a.is_empty() || b.is_empty() || a == b {
        return found;
    }
    match spaced.drawn.get(layer) {
        Some(&drawn)
            if found.as_ref().is_none_or(|f| f.distance < drawn)
                && !spaced.least.iter().any(|s| s.covers(a, b, layer)) =>
        {
            Some(Least {
                distance: drawn,
                by: DRAWN.into(),
            })
        }
        _ => found,
    }
}

/// The spacings as statements for `finish` to check, each refused where it
/// can't mean anything (`check_spacings`): `name`, `frozen` and `stated`
/// are the request's circuit's name, whether its layout is finished, and
/// its statements. Panics where a segment's or a via's net isn't among
/// `nets`, or a via's layer among the metals, which the graph's check
/// refuses before (`proofs::checked`).
#[allow(clippy::too_many_arguments)]
pub fn check_spacings(
    name: &str,
    frozen: bool,
    stated: &[Stated],
    graph: &Graph,
    nets: &HashMap<String, String>,
    pins: &Ordered<String, Shape>,
    drawn: &[Shape],
    tech: &Tech,
) -> Result<Vec<Spaced>, Error> {
    let mut known: BTreeSet<&str> = nets.values().map(String::as_str).collect();
    known.extend(pins.iter().map(|(_, s)| s.net.as_str()));
    known.extend(drawn.iter().map(|s| s.net.as_str()));
    let metals = &tech.pdk().layout.metals;
    let upper = &metals[1.min(metals.len())..];
    let mut on: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for s in &graph.segments {
        on.entry(nets[&s.start].as_str())
            .or_default()
            .insert(&s.layer);
    }
    for n in &graph.nodes {
        if let Some(Kind::Via(via)) = &n.kind {
            let index = |layer: &str| {
                metals
                    .iter()
                    .position(|m| m == layer)
                    .expect("a via's metal")
            };
            let (low, high) = (index(&via.bottom), index(&via.top));
            let layers = on.entry(nets[&via.name].as_str()).or_default();
            layers.extend(metals[low..=high].iter().map(String::as_str));
        }
    }
    for shape in drawn {
        on.entry(&shape.net).or_default().insert(&shape.layer);
    }
    let names: Vec<&str> = graph.spacings.iter().map(|s| s.name.as_str()).collect();
    let mut statements = Vec::new();
    for spacing in &graph.spacings {
        let n = &spacing.name;
        if n.is_empty() || n.starts_with('$') || names.iter().filter(|m| **m == n).count() > 1 {
            return Err(Error::Layout(format!(
                "spacing {}: spacings need unique, nonempty names without a $ prefix",
                quoted(n)
            )));
        }
        if let Some(wrong) = spacing_problem(&spacing.a, &spacing.b, spacing.times) {
            return Err(Error::Layout(format!("spacing {n}: {wrong}")));
        }
        let unknown: Vec<&str> = spacing
            .a
            .iter()
            .chain(&spacing.b)
            .map(String::as_str)
            .filter(|net| !known.contains(net))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if !unknown.is_empty() {
            return Err(Error::Layout(format!(
                "spacing {n}: {} {} no net of the graph, its pins or what is drawn before it",
                unknown.join(" and "),
                if unknown.len() == 1 { "is" } else { "are" }
            )));
        }
        let has = |nets: &[String], layer: &str| {
            nets.iter()
                .any(|net| on.get(net.as_str()).is_some_and(|l| l.contains(layer)))
        };
        let shared = upper
            .iter()
            .any(|layer| has(&spacing.a, layer) && has(&spacing.b, layer));
        if !shared {
            return Err(Error::Layout(format!(
                "spacing {n}: {} and {} have no shapes on one metal of {}, so it keeps nothing apart",
                spacing.a.join(", "),
                spacing.b.join(", "),
                upper.join(", ")
            )));
        }
        let statement = spaced(&spacing.a, &spacing.b, spacing.times);
        if let Some(wrong) = routed_spacing_problem(name, frozen, stated, &statement) {
            return Err(Error::Layout(format!("spacing {n}: {wrong}")));
        }
        statements.push(statement);
    }
    Ok(statements)
}

#[cfg(test)]
#[path = "spacings_tests.rs"]
mod tests;
