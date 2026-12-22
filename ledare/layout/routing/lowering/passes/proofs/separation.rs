// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the proof lacks of one pair of shapes' space (`check_separation`,
//! and [`Pairs`], as `lacks` asks it of many), and the forms
//! in which every part of the proof says what it lacks (`Lacked`) or why it
//! couldn't be made (`Failed`).

use std::cell::OnceCell;
use std::collections::HashMap;

use constraints::Constraints;
use failures::{By, Lack, Lacking, Unseparated};
use geometry::Rect;
use metric::Solver;
use placing::Footprint;
use results::{Clusters, ClustersIndex};
use shapes::Shape;
use spacings::Asked;
use tech::Tech;

#[cfg(test)]
use super::testing;
use super::{proven, separated};

/// What the separation proof lacks of two shapes, with what it says of
/// them (`(Lack, Lacking)`).
pub type Lacked = (Lack, Lacking);

/// Why the separation proof couldn't be made: a value of the request's past
/// the 64 bits in which the rules take a width, or the 32 bits in which the
/// decks take a coordinate, the lowering's refusal in its words (a
/// `LayoutError`); the metric's failure, as a bound that its solve couldn't
/// find; or the rules'.
#[derive(Clone, Debug, PartialEq)]
pub enum Failed {
    Layout(String),
    Metric(metric::Error),
    Rules(tech::Error),
}

impl From<metric::Error> for Failed {
    fn from(error: metric::Error) -> Failed {
        Failed::Metric(error)
    }
}

impl From<tech::Error> for Failed {
    fn from(error: tech::Error) -> Failed {
        Failed::Rules(error)
    }
}

impl From<placing::Wider> for Failed {
    fn from(error: placing::Wider) -> Failed {
        match error {
            placing::Wider::Layout(text) => Failed::Layout(text),
            placing::Wider::Rules(error) => Failed::Rules(error),
        }
    }
}

/// A shape as the solve placed it (`at`): the footprint drawn at the solve's
/// coordinates, or the words of its refusal past 64 bits
/// (`Footprint::shape`).
pub type At<'a> = &'a dyn Fn(&Footprint) -> Result<Shape, String>;

/// Whether the separation proof takes two shapes as one conductor
/// (`one_conductor`, with what the fills found it to read).
pub type One<'a> = &'a dyn Fn(&Footprint, &Footprint) -> bool;

/// What the proof lacks of `a` and `b`, with `lacking`, what it says of
/// them: a fill's lack is its objects', whose shapes it joins
/// (`Footprint.of`), as it stands within what they span.
pub(super) fn lacked(a: &Footprint, b: &Footprint, lacking: Lacking) -> Vec<Lacked> {
    let of = |f: &Footprint| {
        if f.of.is_empty() {
            vec![f.owner.clone()]
        } else {
            f.of.clone()
        }
    };
    let fill = |f: &Footprint| {
        if f.of.is_empty() || f.is_cover() {
            String::new()
        } else {
            f.owner.clone()
        }
    };
    let mut found = Vec::new();
    for first in of(a) {
        for second in of(b) {
            let lack = Lack {
                first: first.clone(),
                first_layer: a.layer.clone(),
                second,
                second_layer: b.layer.clone(),
                first_fill: fill(a),
                second_fill: fill(b),
                // Whether their objects are a pair ruled out is the
                // assembly's to say, which knows the pairs.
                ruled_out: false,
                unseparated: matches!(lacking, Lacking::Unseparated(_)),
            };
            found.push((lack, lacking.clone()));
        }
    }
    found
}

/// What the proof lacks of `a` and `b`, by their owners, that stand nearer
/// than `gap`, which `by` asks, as `statement` says.
pub(super) fn unseparated(
    a: &Footprint,
    b: &Footprint,
    gap: i64,
    by: By,
    statement: String,
    one_net: bool,
) -> Vec<Lacked> {
    let unseparated = Unseparated {
        first: a.owner.clone(),
        first_layer: a.layer.clone(),
        first_net: a.net.clone(),
        second: b.owner.clone(),
        second_layer: b.layer.clone(),
        second_net: b.net.clone(),
        by,
        gap,
        statement,
        one_net,
    };
    lacked(a, b, Lacking::Unseparated(unseparated))
}

/// What `check_separation` reads beyond its two shapes: the spacings that
/// the statements ask (`spaced`), none for none; the space that a MIM
/// capacitor's bottom plate keeps from the first, of another net, or of
/// its own where the decks measure the plate as drawn (`plate`); whether the
/// second is a top plate's projection, which the first may only enclose
/// (`edge`); the arrays' rule (`clustered`); and whether the second is
/// drawn before the routing (`drawn_before`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Separation<'a> {
    pub spaced: Option<&'a Asked>,
    pub plate: i64,
    pub edge: bool,
    pub clustered: Option<&'a Clusters>,
    pub drawn_before: bool,
}

/// Lazy per-layer cache for `spacing::shapes_space` and `tech.is_conductor`
/// inside [`Pairs`], preserving first-error order by querying `tech` on demand.
struct LayerSpaceCache<'a> {
    tech: &'a Tech,
    ids: HashMap<String, usize>,
    names: Vec<String>,
    conductor: Vec<bool>,
    spaces: HashMap<(usize, usize), i64>,
}

impl<'a> LayerSpaceCache<'a> {
    fn new(tech: &'a Tech) -> Self {
        LayerSpaceCache {
            tech,
            ids: HashMap::new(),
            names: Vec::new(),
            conductor: Vec::new(),
            spaces: HashMap::new(),
        }
    }

    fn id(&mut self, layer: &str) -> usize {
        if let Some(&id) = self.ids.get(layer) {
            return id;
        }
        let id = self.names.len();
        self.names.push(layer.to_string());
        self.conductor.push(self.tech.is_conductor(layer));
        self.ids.insert(layer.to_string(), id);
        id
    }

    #[inline]
    fn is_conductor(&self, id: usize) -> bool {
        self.conductor[id]
    }

    #[inline]
    fn shapes_space(&mut self, a: usize, b: usize) -> Result<i64, tech::Error> {
        let key = if a <= b { (a, b) } else { (b, a) };
        if let Some(&space) = self.spaces.get(&key) {
            return Ok(space);
        }
        let space = spacing::shapes_space(self.tech, &self.names[a], &self.names[b])?;
        self.spaces.insert(key, space);
        Ok(space)
    }
}

/// Footprints as the proof of many pairs reads them ([`Pairs::placed`]): the
/// layer of each, and what is found of each once, the first time that a pair
/// asks it, where the solve put it and the wide metal's space at its width.
pub(super) struct Placed<'f> {
    pub(super) footprints: &'f [Footprint],
    /// Each footprint's layer, as [`LayerSpaceCache`] numbers it.
    layers: Vec<usize>,
    rects: Vec<OnceCell<Rect>>,
    wide: Vec<OnceCell<Option<i64>>>,
}

impl Placed<'_> {
    /// The footprint at `i`, with what is found of it.
    pub(super) fn shape(&self, i: usize) -> PlacedShape<'_> {
        PlacedShape {
            footprint: &self.footprints[i],
            layer: self.layers[i],
            rect: &self.rects[i],
            wide: &self.wide[i],
        }
    }

    /// Every footprint in turn ([`Placed::shape`]).
    pub(super) fn shapes(&self) -> impl Iterator<Item = PlacedShape<'_>> {
        (0..self.footprints.len()).map(|i| self.shape(i))
    }
}

/// One footprint of a [`Placed`].
#[derive(Clone, Copy)]
pub(super) struct PlacedShape<'f> {
    pub(super) footprint: &'f Footprint,
    layer: usize,
    rect: &'f OnceCell<Rect>,
    wide: &'f OnceCell<Option<i64>>,
}

impl PlacedShape<'_> {
    /// Its rectangle where the solve put it, which `at` is asked once.
    #[inline]
    pub(super) fn rect(&self, at: At) -> Result<Rect, Failed> {
        if let Some(&rect) = self.rect.get() {
            return Ok(rect);
        }
        let rect = at(self.footprint).map_err(Failed::Layout)?.rect;
        Ok(*self.rect.get_or_init(|| rect))
    }

    /// The wide metal's space at its width, at `rect`: evaluates
    /// `tech.wide_space` once when `narrowest(rect)` fits in 64 bits; falls
    /// back to `placing::wide_space_of` with the pair's refusal message,
    /// `what`, when it exceeds 64 bits.
    #[inline]
    fn wide_space(
        &self,
        tech: &Tech,
        rect: &Rect,
        what: impl FnOnce() -> String,
    ) -> Result<i64, Failed> {
        let layer = &self.footprint.layer;
        if let Some(cached) = self.wide.get() {
            return match *cached {
                Some(space) => Ok(space),
                None => Ok(placing::wide_space_of(
                    tech,
                    layer,
                    placing::narrowest(rect),
                    what,
                )?),
            };
        }
        let width = placing::narrowest(rect);
        let Ok(taken) = i64::try_from(width) else {
            let _ = self.wide.set(None);
            return Ok(placing::wide_space_of(tech, layer, width, what)?);
        };
        let space = tech.wide_space(layer, taken)?;
        let _ = self.wide.set(Some(space));
        Ok(space)
    }
}

/// The gap that the proof needs between two shapes, and what it is of, which
/// its lack says: `shown` is the gap where `by` names more than the layers'
/// space.
struct Needed {
    gap: i64,
    by: By,
    shown: i64,
}

impl Needed {
    /// Takes `gap`, which `by` asks, where it is larger.
    fn ask(&mut self, gap: i64, by: By) {
        if gap > self.gap {
            *self = Needed {
                gap,
                by,
                shown: gap,
            };
        }
    }
}

/// The proof of many pairs, by `constraints`, of shapes where the solve put
/// them (`at`): the rules' space of each two layers, and the arrays' rule
/// indexed, are found once for all of them.
pub(super) struct Pairs<'p, 'a, S: Solver + Clone> {
    pub(super) constraints: &'p mut Constraints<S>,
    pub(super) at: At<'a>,
    spaces: LayerSpaceCache<'a>,
    /// The arrays' rule, which the pairs whose [`Separation`] gives it are
    /// asked by.
    clustered: Option<ClustersIndex<'a>>,
}

impl<'p, 'a, S: Solver + Clone> Pairs<'p, 'a, S> {
    pub(super) fn new(
        tech: &'a Tech,
        constraints: &'p mut Constraints<S>,
        clustered: Option<&'a Clusters>,
        at: At<'a>,
    ) -> Self {
        Pairs {
            constraints,
            at,
            spaces: LayerSpaceCache::new(tech),
            clustered: clustered.map(Clusters::index),
        }
    }

    /// `footprints` as these pairs read them.
    pub(super) fn placed<'f>(&mut self, footprints: &'f [Footprint]) -> Placed<'f> {
        Placed {
            footprints,
            layers: footprints
                .iter()
                .map(|f| self.spaces.id(&f.layer))
                .collect(),
            rects: vec![OnceCell::new(); footprints.len()],
            wide: vec![OnceCell::new(); footprints.len()],
        }
    }

    /// What the proof lacks of the pair ([`check_separation`]).
    pub(super) fn lacked(
        &mut self,
        a: PlacedShape,
        b: PlacedShape,
        given: &Separation,
    ) -> Result<Vec<Lacked>, Failed> {
        let space = self.spaces.shapes_space(a.layer, b.layer)?;
        if a.layer != b.layer && space == 0 {
            return Ok(Vec::new());
        }
        let (r, s) = (a.rect(self.at)?, b.rect(self.at)?);
        if given.edge && r.contains(&s) && encloses(self.constraints, a.footprint, b.footprint)? {
            return Ok(Vec::new());
        }
        let needed = self.needed(space, (a, &r), (b, &s), given)?;
        let (a, b) = (a.footprint, b.footprint);
        if separated(self.constraints, a, b, needed.gap.into(), Some((&r, &s)))? {
            return Ok(Vec::new());
        }
        let statement = match needed.by {
            // Of the plate's own net, the plate as the decks measure it drawn,
            // which they hold from every net's metal that doesn't touch it.
            By::BottomPlate if a.net == b.net => "whatever the net".to_string(),
            By::Spacing => given
                .spaced
                .and_then(|spaced| spacings::least(spaced, a, b))
                .map_or_else(String::new, |l| l.by),
            _ => String::new(),
        };
        let unseparated = Unseparated {
            first: a.object().to_string(),
            first_layer: a.layer.clone(),
            first_net: a.net.clone(),
            second: b.object().to_string(),
            second_layer: b.layer.clone(),
            second_net: b.net.clone(),
            by: needed.by,
            gap: needed.shown,
            statement,
            one_net: a.net == b.net && !given.edge,
        };
        Ok(lacked(a, b, Lacking::Unseparated(unseparated)))
    }

    /// The largest of the gaps that the pair is asked, each shape with where
    /// the solve put it: its layers' `space` and the wide metal's at either's
    /// width, or none where `b` is a top plate's projection; a bottom
    /// plate's; the statements' distance; and the arrays' gap.
    fn needed(
        &self,
        space: i64,
        (a, r): (PlacedShape, &Rect),
        (b, s): (PlacedShape, &Rect),
        given: &Separation,
    ) -> Result<Needed, Failed> {
        let (first, second) = (a.footprint, b.footprint);
        let (mut gap, mut by) = (space, By::None);
        if given.edge {
            (gap, by) = (0, By::TopPlate);
        } else if a.layer == b.layer && self.spaces.is_conductor(a.layer) {
            let what = |f: &Footprint, rect: &Rect| {
                #[cfg(test)]
                testing::count(|c| c.labels += 1);
                format!(
                    "the proof of {} and {}: {}'s {} {rect}",
                    first.owner, second.owner, f.owner, f.layer
                )
            };
            let tech = self.spaces.tech;
            gap = gap
                .max(a.wide_space(tech, r, || what(first, r))?)
                .max(b.wide_space(tech, s, || what(second, s))?);
        }
        let mut needed = Needed { gap, by, shown: 0 };
        needed.ask(given.plate, By::BottomPlate);
        if given.edge {
            return Ok(needed);
        }
        if let Some(spaced) = given.spaced {
            needed.ask(spacings::least_distance(spaced, first, second), By::Spacing);
        }
        if given.clustered.is_some()
            && let Some(arrays) = &self.clustered
        {
            let array = if given.drawn_before {
                arrays.before_gap(first, second, None)
            } else {
                arrays.gap(first, second, None)
            };
            // A pass refuses its selection's gap past 64 bits before it draws
            // and proves (`array_rule::gaps_held`), and a drawing's decision
            // holds it in 64.
            let array = i64::try_from(array).expect("an arrays' gap held in 64 bits");
            needed.ask(array, By::Array);
        }
        Ok(needed)
    }
}

/// Whether the relations hold `b` within `a`, by each edge in turn.
fn encloses<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
) -> Result<bool, Failed> {
    for (low, high) in [
        (&b.x0, &a.x0),
        (&a.x1, &b.x1),
        (&b.y0, &a.y0),
        (&a.y1, &b.y1),
    ] {
        if !proven(constraints, low, high, 0, true)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Nothing, if the proof keeps `a` and `b` apart, by the rules or, for two
/// nets that a spacing keeps apart on their layer, by its distance, or,
/// for two vias' cuts that the arrays' rule holds apart, by its gap, or a
/// via's cut and a cut drawn before the routing the gap that it gives
/// them, or, where `b` is a MIM capacitor's bottom plate, by the plate's
/// space (`Separation.plate`); or by enclosure of a top plate where `b` is its
/// projection; else what it lacks, with what it says of them. The proof is
/// sought only on the sides on which the two are that far apart where the
/// solve put them (`at`, `separated`), as decisions/routing.md,
/// "A clearance proof is sought only where ...", says. A width past the 64
/// bits in which the rules take it is refused before they take it.
pub fn check_separation<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
    at: At,
    given: &Separation,
) -> Result<Vec<Lacked>, Failed> {
    let mut pairs = Pairs::new(tech, constraints, given.clustered, at);
    let first = pairs.placed(std::slice::from_ref(a));
    let second = pairs.placed(std::slice::from_ref(b));
    pairs.lacked(first.shape(0), second.shape(0), given)
}

#[cfg(test)]
#[path = "separation_tests.rs"]
mod tests;
