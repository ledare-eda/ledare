// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the proof lacks of one pair of shapes' space (`check_separation`,
//! and `check_separation_cached`, as `lacks` asks it of many), and the forms
//! in which every part of the proof says what it lacks (`Lacked`) or why it
//! couldn't be made (`Failed`).

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap};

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
/// inside [`lacks`], preserving first-error order by querying `tech` on demand.
pub(super) struct LayerSpaceCache<'a> {
    tech: &'a Tech,
    ids: HashMap<String, usize>,
    names: Vec<String>,
    conductor: Vec<bool>,
    spaces: HashMap<(usize, usize), i64>,
}

impl<'a> LayerSpaceCache<'a> {
    pub(super) fn new(tech: &'a Tech) -> Self {
        LayerSpaceCache {
            tech,
            ids: HashMap::new(),
            names: Vec::new(),
            conductor: Vec::new(),
            spaces: HashMap::new(),
        }
    }

    pub(super) fn id(&mut self, layer: &str) -> usize {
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

/// Evaluates `at(f)` once into `cell`, returning its rectangle.
#[inline]
pub(super) fn rect_once(cell: &OnceCell<Rect>, f: &Footprint, at: At) -> Result<Rect, Failed> {
    if let Some(&rect) = cell.get() {
        return Ok(rect);
    }
    let rect = at(f).map_err(Failed::Layout)?.rect;
    Ok(*cell.get_or_init(|| rect))
}

/// Evaluates `tech.wide_space` once into `cell` when `narrowest(rect)` fits in
/// 64 bits; falls back to `placing::wide_space_of` with the pair's refusal
/// message when it exceeds 64 bits.
#[inline]
fn wide_space_once(
    cell: &OnceCell<Option<i64>>,
    tech: &Tech,
    f: &Footprint,
    rect: &Rect,
    what: impl FnOnce() -> String,
) -> Result<i64, Failed> {
    if let Some(cached) = cell.get() {
        return match *cached {
            Some(space) => Ok(space),
            None => Ok(placing::wide_space_of(
                tech,
                &f.layer,
                placing::narrowest(rect),
                what,
            )?),
        };
    }
    let width = placing::narrowest(rect);
    let Ok(taken) = i64::try_from(width) else {
        let _ = cell.set(None);
        return Ok(placing::wide_space_of(tech, &f.layer, width, what)?);
    };
    let space = tech.wide_space(&f.layer, taken)?;
    let _ = cell.set(Some(space));
    Ok(space)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn check_separation_cached<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
    la: usize,
    lb: usize,
    cell_a: &OnceCell<Rect>,
    cell_b: &OnceCell<Rect>,
    wide_a: &OnceCell<Option<i64>>,
    wide_b: &OnceCell<Option<i64>>,
    layer_spaces: &mut LayerSpaceCache<'_>,
    clustered_idx: Option<&ClustersIndex<'_>>,
    at: At,
    given: &Separation,
) -> Result<Vec<Lacked>, Failed> {
    let mut gap = layer_spaces.shapes_space(la, lb)?;
    if la != lb && gap == 0 {
        return Ok(Vec::new());
    }
    let (r, s) = (rect_once(cell_a, a, at)?, rect_once(cell_b, b, at)?);
    let edge = given.edge;
    if edge && r.contains(&s) {
        let mut enclosed = true;
        for (low, high) in [
            (&b.x0, &a.x0),
            (&a.x1, &b.x1),
            (&b.y0, &a.y0),
            (&a.y1, &b.y1),
        ] {
            if !proven(constraints, low, high, 0, true)? {
                enclosed = false;
                break;
            }
        }
        if enclosed {
            return Ok(Vec::new());
        }
    }
    if edge {
        gap = 0;
    } else if la == lb && layer_spaces.is_conductor(la) {
        let what = |f: &Footprint, rect: &Rect| {
            #[cfg(test)]
            testing::count(|c| c.labels += 1);
            format!(
                "the proof of {} and {}: {}'s {} {rect}",
                a.owner, b.owner, f.owner, f.layer
            )
        };
        gap = gap
            .max(wide_space_once(wide_a, tech, a, &r, || what(a, &r))?)
            .max(wide_space_once(wide_b, tech, b, &s, || what(b, &s))?);
    }
    let mut by = By::None;
    let mut shown = 0;
    if edge {
        by = By::TopPlate;
    }
    if given.plate > gap {
        gap = given.plate;
        (by, shown) = (By::BottomPlate, given.plate);
    }
    if !edge && let Some(spaced) = given.spaced {
        let dist = spacings::least_distance(spaced, a, b);
        if dist > gap {
            gap = dist;
            (by, shown) = (By::Spacing, dist);
        }
    }
    let array = match clustered_idx {
        Some(idx) if !edge => {
            if given.drawn_before {
                idx.before_gap(a, b, None)
            } else {
                idx.gap(a, b, None)
            }
        }
        _ => 0,
    };
    let array = i64::try_from(array).expect("an arrays' gap held in 64 bits");
    if array > gap {
        gap = array;
        (by, shown) = (By::Array, array);
    }
    if separated(constraints, a, b, gap.into(), Some((&r, &s)))? {
        return Ok(Vec::new());
    }
    let statement = match by {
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
        by,
        gap: shown,
        statement,
        one_net: a.net == b.net && !edge,
    };
    Ok(lacked(a, b, Lacking::Unseparated(unseparated)))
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
    let mut gap = spacing::shapes_space(tech, &a.layer, &b.layer)?;
    if a.layer != b.layer && gap == 0 {
        return Ok(Vec::new());
    }
    let (r, s) = (
        at(a).map_err(Failed::Layout)?.rect,
        at(b).map_err(Failed::Layout)?.rect,
    );
    let edge = given.edge;
    if edge && r.contains(&s) {
        let mut enclosed = true;
        for (low, high) in [
            (&b.x0, &a.x0),
            (&a.x1, &b.x1),
            (&b.y0, &a.y0),
            (&a.y1, &b.y1),
        ] {
            if !proven(constraints, low, high, 0, true)? {
                enclosed = false;
                break;
            }
        }
        if enclosed {
            return Ok(Vec::new());
        }
    }
    if edge {
        gap = 0;
    } else if a.layer == b.layer && tech.is_conductor(&a.layer) {
        let what = |f: &Footprint, rect: &Rect| {
            #[cfg(test)]
            testing::count(|c| c.labels += 1);
            format!(
                "the proof of {} and {}: {}'s {} {rect}",
                a.owner, b.owner, f.owner, f.layer
            )
        };
        gap = gap
            .max(placing::wide_space_of(
                tech,
                &a.layer,
                placing::narrowest(&r),
                || what(a, &r),
            )?)
            .max(placing::wide_space_of(
                tech,
                &b.layer,
                placing::narrowest(&s),
                || what(b, &s),
            )?);
    }
    // What the gap that the proof needs is of, which its lack says.
    let mut by = By::None;
    let mut shown = 0;
    if edge {
        by = By::TopPlate;
    }
    if given.plate > gap {
        gap = given.plate;
        (by, shown) = (By::BottomPlate, given.plate);
    }
    if !edge && let Some(spaced) = given.spaced {
        let dist = spacings::least_distance(spaced, a, b);
        if dist > gap {
            gap = dist;
            (by, shown) = (By::Spacing, dist);
        }
    }
    let none = BTreeSet::new();
    let array = match given.clustered {
        Some(clustered) if !edge => {
            if given.drawn_before {
                clustered.before_gap(a, b, &none)
            } else {
                clustered.gap(a, b, &none)
            }
        }
        _ => 0,
    };
    // A pass refuses its selection's gap past 64 bits before it draws and
    // proves (`array_rule::gaps_held`), and a drawing's decision holds it
    // in 64.
    let array = i64::try_from(array).expect("an arrays' gap held in 64 bits");
    if array > gap {
        gap = array;
        (by, shown) = (By::Array, array);
    }
    if separated(constraints, a, b, gap.into(), Some((&r, &s)))? {
        return Ok(Vec::new());
    }
    let statement = match by {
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
        by,
        gap: shown,
        statement,
        one_net: a.net == b.net && !edge,
    };
    Ok(lacked(a, b, Lacking::Unseparated(unseparated)))
}

#[cfg(test)]
#[path = "separation_tests.rs"]
mod tests;
