// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each via's pads, by the ways and the options of its cuts and by the ways
//! that a pad may run at its pin (`via_pads`), and where they stand: as
//! footprints, at the nodes that hold them, and at its pin, its junction or
//! its track (`via_placed`).

use std::collections::BTreeSet;

use constraints::Constraints;
use devices::primitives::{self, Around, Stack};
use exact::Ordered;
use geometry::Rect;
use graph_rows::{Track, landing_layer};
use graph_rust_proto::ledare::routing::{Segment, Via};
use metric::Solver;
use placing::{Footprint, Region, Wide};
use proofs::um;
use reading::Read;
use results::{CutChoice, Way, way};
use shapes::Shape;
use tech::Tech;
use via_rows::OptionRows;

use super::drawable::{pads_drawable_as, pads_held, regions_held};
use super::pad_sets::{Padded, Pads, stands_at};
use super::region_fit::{pad_box_on_layer, rect_bounds_for_footprint, round_out_region};
use super::{Error, add, names, of};

/// A via's pads as the rules draw them, of no known source
/// (`Shape::new`).
fn shapes_of(drawn: Vec<devices::Shape>) -> Vec<Shape> {
    drawn
        .into_iter()
        .map(|s| Shape::new(&s.layer, s.rect, &s.net))
        .collect()
}

/// A via's pads, its first option's where the solve chooses its cuts; the
/// layer of the native pin whose landing it sizes, if it does (`sized`); and
/// the regions that its cuts fill with arrays (`regions`).
pub(super) struct ViaPads {
    pub(super) pads: Vec<Shape>,
    sized: Option<String>,
    regions: Ordered<String, widths::Region>,
}

/// A pin that takes part in choosing the ways that a via's pads run
/// (`participating_pins`): its metal, its pin's maximal rectangles where its
/// checked pin isn't a rectangle (`cover`), and whether the via lands an
/// access from it rather than standing at it (`of_access`).
struct ParticipatingPin<'a> {
    pin: &'a Shape,
    cover: Option<Vec<Rect>>,
    of_access: bool,
}

/// What draws via `n`'s pads in each way of its cuts and each way that its
/// pads may run: the metals where they meet area without an area of their
/// own (`landed`), its cuts' figures at a matched device's metal (`around`)
/// and the pins that its pads must fit (`pins`).
struct Drawing<'a> {
    tech: &'a Tech,
    n: &'a Via,
    net: &'a str,
    landed: Vec<String>,
    around: Option<&'a Around>,
    pins: Vec<ParticipatingPin<'a>>,
    grid: i128,
}

impl Drawing<'_> {
    /// The via's pads and cuts about its point with its cuts filling
    /// `regions` and its pads running as `horizontal` says on its layers.
    fn draw(
        &self,
        regions: &[(String, Rect)],
        horizontal: primitives::Horizontal,
    ) -> Result<Vec<Shape>, Error> {
        let (tech, n) = (self.tech, self.n);
        pads_drawable_as(tech, n, regions, self.around, &horizontal)?;
        let stack = Stack {
            horizontal,
            landed: self.landed.clone(),
            regions: regions.to_vec(),
            around: self.around.cloned().unwrap_or_default(),
            ..Stack::default()
        };
        Ok(shapes_of(primitives::via(
            tech, &n.bottom, &n.top, 0, 0, self.net, &stack,
        )?))
    }

    /// One way of the via's cuts, filling `regions`, in each feasible
    /// orientation of its pads: evaluate each participating pin layer
    /// independently and take the Cartesian product of feasible orientations
    /// across layers (usually 1 or 2, at most 4 when two overlying checked
    /// pins both admit two orientations).
    fn orientations(&self, regions: &Ordered<String, Region>) -> Result<Vec<Vec<Shape>>, Error> {
        let regions = regions_held(self.n, regions)?;
        pads_held(self.tech, self.n, &regions, self.around)?;
        let pads = self.draw(&regions, Vec::new())?;
        if self.pins.is_empty() {
            return Ok(vec![pads]);
        }
        let mut combos: Vec<primitives::Horizontal> = vec![Vec::new()];
        for at in &self.pins {
            let layer = &at.pin.layer;
            let turned = (
                layer.clone(),
                !primitives::default_horizontal(self.tech, layer),
            );
            let flags = self.turns_at(at, &pads, &regions, &turned)?;
            let mut next = Vec::with_capacity(combos.len() * flags.len());
            for combo in &combos {
                for &turn in &flags {
                    let mut entry = combo.clone();
                    if turn {
                        entry.push(turned.clone());
                    }
                    next.push(entry);
                }
            }
            combos = next;
        }
        let mut out = Vec::with_capacity(combos.len());
        for combo in combos {
            if combo.is_empty() {
                out.push(pads.clone());
            } else {
                out.push(self.draw(&regions, combo)?);
            }
        }
        Ok(out)
    }

    /// The ways, turned or not, that the via's pad on the layer of pin `at`
    /// may run there, `pads` being drawn as its layers run and `turned` turning
    /// it on that layer. At a rectangular pin, as its layer runs where that
    /// fits, the turned pad being tried only where it doesn't; at a checked
    /// pin of another shape, each that fits, both only where their boxes
    /// differ. Where the turned pad alone fits an access's pin and its box
    /// differs, both, as that pad may escape its pin. As its layer runs where
    /// neither fits.
    fn turns_at(
        &self,
        at: &ParticipatingPin,
        pads: &[Shape],
        regions: &[(String, Rect)],
        turned: &(String, bool),
    ) -> Result<Vec<bool>, Error> {
        let pin = at.pin;
        let pads_distinct = |along: &[Shape]| match (
            pad_box_on_layer(pads, &pin.layer),
            pad_box_on_layer(along, &pin.layer),
        ) {
            (Some(a), Some(b)) => round_out_region(a, self.grid) != round_out_region(b, self.grid),
            _ => false,
        };
        let Some(rects) = &at.cover else {
            if fits_pin(pads, pin) {
                return Ok(vec![false]);
            }
            let along = self.draw(regions, vec![turned.clone()])?;
            return Ok(if !fits_pin(&along, pin) {
                vec![false]
            } else if at.of_access && pads_distinct(&along) {
                vec![false, true]
            } else {
                vec![true]
            });
        };
        let along = self.draw(regions, vec![turned.clone()])?;
        let def_fits = fits_pin_region(pads, pin, rects, self.grid);
        let rot_fits = fits_pin_region(&along, pin, rects, self.grid);
        let distinct = pads_distinct(&along);
        Ok(match (def_fits, rot_fits) {
            (true, true) if distinct => vec![false, true],
            (false, true) if at.of_access && distinct => vec![false, true],
            (true, _) => vec![false],
            (false, true) => vec![true],
            (false, false) => vec![false],
        })
    }

    /// The layers of the pins on which the pads of some set of orientations
    /// in `sets` differ.
    fn varying_layers(&self, sets: &[&[Vec<Shape>]]) -> Vec<String> {
        let mut varying = Vec::new();
        for at in &self.pins {
            let layer = &at.pin.layer;
            let rounded = |shapes: &[Shape]| {
                pad_box_on_layer(shapes, layer).map(|r| round_out_region(r, self.grid))
            };
            let differs = sets.iter().any(|orients| {
                orients
                    .split_first()
                    .is_some_and(|(first, rest)| rest.iter().any(|o| rounded(o) != rounded(first)))
            });
            if differs {
                varying.push(layer.clone());
            }
        }
        varying
    }
}

/// The metals on which via `n`'s pads need no area of their own, `meeting` the
/// segments at its point; not `sized`, the layer of the native pin whose
/// landing it sizes.
fn landed_layers(read: &Read, n: &Via, meeting: &[Segment], sized: Option<&String>) -> Vec<String> {
    // Incident runs meet area directly or through checked native metal.
    // Pads need enclosure, not another independent area rectangle.
    let mut landed: BTreeSet<String> = match &n.at {
        Some(at) if read.terminals.contains_key(at.as_str()) => read
            .layers
            .get(at.as_str())
            .expect("a node's metals")
            .clone(),
        _ => BTreeSet::new(),
    };
    if let Some(layer) = landing_layer(n) {
        // The track's metal, which meets area.
        landed.insert(layer.to_string());
    }
    landed.extend(meeting.iter().map(|s| s.layer.clone()));
    if let Some(sized) = sized {
        landed.remove(sized);
    }
    landed.into_iter().collect()
}

/// The pins that via `n`'s pads must fit: the one that it stands at, and of
/// the accesses that it lands, one on each other layer.
fn participating_pins<'a>(read: &'a Read, n: &Via) -> Vec<ParticipatingPin<'a>> {
    // Track participating pin constraints independently per conductor layer so
    // a via standing directly at an upper-layer terminal while also serving as
    // an `access()` landing from a lower-layer checked pin evaluates pad
    // orientations on both layers independently.
    let cover = |pin: &str| {
        read.nonrectangular_pin(pin)
            .map(|checked| checked.region.maximal_rectangles())
    };
    let direct_pin =
        n.at.as_deref()
            .filter(|at| read.terminals.contains_key(*at));
    let mut participating: Vec<ParticipatingPin> = Vec::new();
    if let Some(at) = direct_pin
        && let Some(pin) = read.terminals.get(at)
    {
        participating.push(ParticipatingPin {
            pin,
            cover: cover(at),
            of_access: false,
        });
    }
    for acc in &read.graph.accesses {
        if acc.landing != n.name
            || Some(acc.pin.as_str()) == direct_pin
            || !read.checked_pins.contains_key(acc.pin.as_str())
        {
            continue;
        }
        let Some(pin) = read.terminals.get(acc.pin.as_str()) else {
            continue;
        };
        if participating.iter().any(|p| p.pin.layer == pin.layer) {
            continue;
        }
        participating.push(ParticipatingPin {
            pin,
            cover: cover(&acc.pin),
            of_access: true,
        });
    }
    participating
}

/// Via `n`'s pads (`ViaPads`), with its pads for each of the kind's ways and
/// by option where the solve chooses its cuts, and by the ways that they may
/// run where there are several (`pad_sets`).
pub(super) fn via_pads(
    read: &Read,
    pad_sets: &mut Pads,
    n: &Via,
    padded: &Padded,
) -> Result<ViaPads, Error> {
    let tech = read.tech;
    let alias = of(&read.alias, &n.name);
    let net = of(&read.nets, &n.name);
    let meeting: &[Segment] = read.incident.get(alias.as_str()).map_or(&[], Vec::as_slice);
    let sized = padded.sized_landings.get(n.name.as_str()).cloned();
    let around = padded.around.get(n.name.as_str());
    let continued: BTreeSet<String> = read.continued.iter().map(|(s, _)| s.clone()).collect();
    let left = padded
        .left_out
        .get(net.as_str())
        .map_or(&[][..], Vec::as_slice);
    // Its stack's figures, before the regions' inset reads them.
    pads_held(tech, n, &[], around)?;
    let regions = widths::arrays(
        tech,
        n,
        meeting,
        &read.stated,
        &continued,
        &read.terminals,
        &read.rails,
        &read.terminal_pins,
        &read.tracks,
        left,
        around,
    )?;
    let drawing = Drawing {
        tech,
        n,
        net,
        landed: landed_layers(read, n, meeting, sized.as_ref()),
        around,
        pins: participating_pins(read, n),
        grid: i128::from(tech.grid()),
    };
    let base_orients = drawing.orientations(&regions)?;
    let pads = if let Some((choice, mine)) = pad_sets.chosen_of.get(n.name.as_str()).cloned() {
        let squares_within = n.at.as_deref().filter(|at| padded.within.contains_key(*at));
        let ways = ways_drawn(
            read,
            &drawing,
            &mine,
            &regions,
            base_orients,
            squares_within,
        )?;
        chosen_pads(pad_sets, &drawing, &choice, &ways)
    } else {
        let pads = base_orients[0].clone();
        if base_orients.len() > 1 {
            let varying = drawing.varying_layers(&[&base_orients]);
            pad_sets
                .fixed_orient_pads
                .insert(n.name.clone(), base_orients);
            pad_sets.orient_layers.insert(n.name.clone(), varying);
        }
        pads
    };
    Ok(ViaPads {
        pads,
        sized,
        regions,
    })
}

/// A way of a via's cuts: its pads by the ways that they may run, and the
/// square within its pin that its first cut keeps, if it keeps one.
struct WayDrawn {
    orients: Vec<Vec<Shape>>,
    square: Option<Region>,
}

/// The pads of `drawing`'s via for each of the kind's ways, one cut, drawn as
/// `one`, or two along either axis of the cuts `mine` of its stack, whatever
/// its options, which name the ways; `regions` those that its other cuts
/// fill; and the square that two cuts keep within its pin `at`, where that is
/// a matched device's.
fn ways_drawn(
    read: &Read,
    drawing: &Drawing,
    mine: &BTreeSet<String>,
    regions: &Ordered<String, widths::Region>,
    one: Vec<Vec<Shape>>,
    at: Option<&str>,
) -> Result<Ordered<Way, WayDrawn>, Error> {
    let (tech, n) = (drawing.tech, drawing.n);
    let mut ways: Ordered<Way, WayDrawn> = Ordered::new();
    ways.insert(
        Way::One,
        WayDrawn {
            orients: one,
            square: None,
        },
    );
    for axis in [Way::X, Way::Y] {
        let mut axes: Ordered<String, Way> = Ordered::new();
        for cut in mine {
            axes.insert(cut.clone(), axis);
        }
        let mut squares: Ordered<String, Vec<Region>> = Ordered::new();
        if let Some(at) = at {
            squares.insert(at.to_string(), Vec::new());
        }
        via_rows::within_two(tech, n, &read.terminals, &axes, &mut squares)?;
        let square = at
            .and_then(|at| squares.get(at))
            .and_then(|found| found.first())
            .copied();
        let two = via_rows::two_cuts(tech, n, regions, &axes, drawing.around)?;
        let orients = drawing.orientations(&two)?;
        ways.insert(axis, WayDrawn { orients, square });
    }
    Ok(ways)
}

/// The pads of `drawing`'s via, whose cuts the solve chooses by `choice`,
/// into `pad_sets` by way and by option, as `ways` draws them; its first
/// option's, which is given.
fn chosen_pads(
    pad_sets: &mut Pads,
    drawing: &Drawing,
    choice: &CutChoice,
    ways: &Ordered<Way, WayDrawn>,
) -> Vec<Shape> {
    let name = &drawing.n.name;
    let sets: Vec<&[Vec<Shape>]> = ways.iter().map(|(_, way)| way.orients.as_slice()).collect();
    let varying_layers = drawing.varying_layers(&sets);
    let mut kind_pads: Ordered<Way, Vec<Shape>> = Ordered::new();
    for (w, WayDrawn { orients, .. }) in ways.iter() {
        // Combine all feasible orientations on `varying_layers` into the
        // way's shape list so `open_orders` and `sides` (which take
        // `Rect::bounding` per layer) cover both default and rotated pads.
        let mut combined = orients[0].clone();
        combined.extend(
            orients[1..]
                .iter()
                .flat_map(|o| o.iter().filter(|s| varying_layers.contains(&s.layer)))
                .cloned(),
        );
        kind_pads.insert(*w, combined);
    }
    let by_option: Vec<&WayDrawn> = choice
        .options
        .iter()
        .map(|o| ways.get(&way(o)).expect("a way's pads"))
        .collect();
    if by_option.iter().any(|way| way.orients.len() > 1) {
        let sets: Vec<&[Vec<Shape>]> = by_option.iter().map(|way| way.orients.as_slice()).collect();
        let varying = drawing.varying_layers(&sets);
        pad_sets.option_orientations.insert(
            name.clone(),
            by_option.iter().map(|way| way.orients.clone()).collect(),
        );
        pad_sets.orient_layers.insert(name.clone(), varying);
    }
    let pads: Vec<Vec<Shape>> = by_option.iter().map(|way| way.orients[0].clone()).collect();
    let first = pads[0].clone();
    pad_sets.kind_pads.insert(name.clone(), kind_pads);
    pad_sets.option_pads.insert(name.clone(), pads);
    pad_sets.option_within.insert(
        name.clone(),
        by_option.iter().map(|way| way.square).collect(),
    );
    first
}

/// Whether `pads`, a via's at `pin`, its point at the origin, fit the pin on
/// its layer, as wide and as tall as the pin or less (`fits_pin`): each of
/// its pads on the pin's layer, by its spans in i128, where a pin's edges
/// within 64 bits may span past them. Its pads on other layers aren't the
/// pin's to hold; a via with none on the pin's layer fits it. The way that a
/// pad runs is chosen by it (`via_pads`), as the window that holds the pads
/// within the pin (`window`) reads the same pads.
fn fits_pin(pads: &[Shape], pin: &Shape) -> bool {
    let span = |low: i64, high: i64| i128::from(high) - i128::from(low);
    let (width, height) = (
        span(pin.rect.x0, pin.rect.x1),
        span(pin.rect.y0, pin.rect.y1),
    );
    pads.iter()
        .filter(|p| p.layer == pin.layer)
        .all(|p| span(p.rect.x0, p.rect.x1) <= width && span(p.rect.y0, p.rect.y1) <= height)
}

/// Whether every pad of `pads` on `pin.layer` fits inside at least one maximal
/// rectangle of `rects` on `grid`.
fn fits_pin_region(pads: &[Shape], pin: &Shape, rects: &[Rect], grid: i128) -> bool {
    pads.iter().filter(|p| p.layer == pin.layer).all(|p| {
        let fp = Region::of(&p.rect);
        rects
            .iter()
            .any(|r| rect_bounds_for_footprint(r, fp, 0, 0, grid).is_some())
    })
}

/// The area of `r`, exact: the product of its two spans, each below 2^64,
/// in u128, which holds every such product.
fn area(r: &Rect) -> u128 {
    let span = |low: i64, high: i64| (i128::from(high) - i128::from(low)).unsigned_abs();
    span(r.x0, r.x1) * span(r.y0, r.y1)
}

/// Via `n`'s pads, `drawn`, as footprints and at the nodes that hold them, by
/// option where the solve chooses its cuts, at its pin or junction and on
/// its track; and why its pads are as wide as they are, and whether a
/// landing's pad meets its pin's native area.
pub(super) fn via_placed<S: Solver + Clone>(
    read: &mut Read,
    pad_sets: &mut Pads,
    n: &Via,
    drawn: ViaPads,
    constraints: &mut Constraints<S>,
    footprints: &mut Vec<Footprint>,
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    let ViaPads {
        pads,
        sized,
        regions,
    } = drawn;
    if !regions.is_empty() {
        widened_by_arrays(read, pad_sets, n, &regions);
    }
    let alias = of(&read.alias, &n.name).clone();
    if let Some(sized) = &sized
        && meets_area(read.tech, &pads, sized)?
    {
        read.native_area.insert((alias.clone(), sized.clone()));
    }
    let net = of(&read.nets, &n.name);
    let chosen = pad_sets.chosen_of.get(n.name.as_str()).cloned();
    // The pads that the solve chooses among: of each option of its cuts, each
    // in every way that its pads may run, or of those ways alone.
    let options: Option<Vec<Vec<Shape>>> = match pad_sets.option_orientations.get(n.name.as_str()) {
        Some(by_option) => Some(by_option.iter().flatten().cloned().collect()),
        None => pad_sets
            .option_pads
            .get(n.name.as_str())
            .or_else(|| pad_sets.fixed_orient_pads.get(n.name.as_str()))
            .cloned(),
    };
    let is_fixed_orient = chosen.is_none() && options.is_some();
    if let Some(options) = options {
        let grid = read.tech.grid();
        let (fps, variables, rows) =
            via_rows::choice_footprints(&n.name, net, &options, &alias, grid, "pad");
        for difference in via_rows::edge_bounds(&rows) {
            add(constraints, &difference)?;
        }
        footprints.extend(fps.iter().cloned());
        if let Some((choice, _)) = &chosen {
            let by = option_rows
                .by
                .get_mut(choice.name.as_str())
                .expect("a choice's options");
            chosen_held(pad_sets, n, fps, variables, rows, by);
        } else {
            stands_at(&mut pad_sets.fixed_orient_at, n);
            pad_sets.fixed_orient_fps.insert(n.name.clone(), fps);
            pad_sets.fixed_orient_rows.insert(n.name.clone(), rows);
        }
    } else {
        let joins = BTreeSet::from([alias.clone()]);
        footprints.extend(
            pads.iter()
                .map(|s| placing::at(&n.name, &n.name, s, joins.clone())),
        );
    }
    let of_choice = chosen.is_some();
    for s in &pads {
        pad_sets.push_marked(&n.name, s.clone(), of_choice, is_fixed_orient);
    }
    if let Some(at) = &n.at {
        for axis in ["x", "y"] {
            constraints.equal(
                &format!("{}.{axis}", n.name),
                &format!("{at}.{axis}"),
                &format!("{} at {at}", n.name),
                &names(&[&n.name, at]),
                "",
            )?;
        }
        let layers = read.layers.get(at.as_str()).expect("a node's metals");
        for s in pads.iter().filter(|s| layers.contains(&s.layer)) {
            pad_sets.push_marked(at, s.clone(), of_choice, is_fixed_orient);
        }
    }
    on_its_track(read, n, constraints)
}

/// Why via `n`'s pads are as wide as they are, whose cuts fill
/// `stated_regions`, one or more; and its pin, where those cuts touch the
/// pin's own layer (`Pads::array_at`).
fn widened_by_arrays(
    read: &mut Read,
    pad_sets: &mut Pads,
    n: &Via,
    stated_regions: &Ordered<String, widths::Region>,
) {
    // Its arrays' pads, which a width makes, as a conflict says.
    let across = stated_regions
        .iter()
        .map(|(_, r)| (r.x1 - r.x0).max(r.y1 - r.y0))
        .max()
        .expect("a region");
    let why = format!(
        "its cuts arrays, its pads up to {} um across by {}",
        um(across),
        widths::named(&read.graph.widths, of(&read.nets, &n.name))
    );
    read.widened_by.insert(n.name.clone(), why);
    if let Some(at) = n.at.as_deref()
        && let Some(terminal) = read.terminals.get(at)
        && stated_regions.iter().any(|(cut, _)| {
            read.tech
                .connects(cut)
                .is_ok_and(|layers| layers.iter().any(|l| l == &terminal.layer))
        })
    {
        pad_sets.array_at.insert(at.to_string());
    }
}

/// Whether one of `pads` on `layer` meets the layer's minimum area alone.
fn meets_area(tech: &Tech, pads: &[Shape], layer: &str) -> Result<bool, Error> {
    for s in pads.iter().filter(|s| s.layer == layer) {
        let need = tech.area(layer)?;
        if need <= 0 || area(&s.rect) >= need.unsigned_abs().into() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Via `n`, whose cuts the solve chooses, with its footprints `fps`, whose
/// edges are `variables`, at the nodes where it stands (`pad_sets`), and each
/// option's rows into `by`: `rows` by option, or by option and way where its
/// pads may run either way at its pin, whose ways then hold the edges on the
/// layers that they vary on, and an option of several ways only the least of
/// them.
fn chosen_held(
    pad_sets: &mut Pads,
    n: &Via,
    fps: Vec<Footprint>,
    variables: Vec<String>,
    rows: Vec<Vec<Wide>>,
    by: &mut [Vec<Wide>],
) {
    stands_at(&mut pad_sets.choice_at, n);
    pad_sets.choice_fps.insert(n.name.clone(), fps);
    let Some(ways) = pad_sets.option_orientations.get(n.name.as_str()) else {
        for (k, differences) in rows.into_iter().enumerate() {
            by[k].extend(differences);
        }
        pad_sets.edge_vars.insert(n.name.clone(), variables);
        return;
    };
    let pin_prefixes: Vec<String> = pad_sets
        .orient_layers
        .get(n.name.as_str())
        .expect("orient layers")
        .iter()
        .map(|l| format!("$pad.{}.{l}.", n.name))
        .collect();
    let of_pin = |variable: &str| pin_prefixes.iter().any(|p| variable.starts_with(p));
    let mut orient_rows: Vec<Vec<Vec<Wide>>> = Vec::with_capacity(ways.len());
    let mut rest = rows.as_slice();
    for (k, orients) in ways.iter().enumerate() {
        let (by_way, after) = rest.split_at(orients.len());
        rest = after;
        if let [only] = by_way {
            by[k].extend(only.iter().cloned());
        } else {
            by[k].extend(via_rows::edge_bounds(by_way));
        }
        let pin_only = |rows: &Vec<Wide>| {
            rows.iter()
                .filter(|d| of_pin(&d.before) || of_pin(&d.after))
                .cloned()
                .collect()
        };
        orient_rows.push(by_way.iter().map(pin_only).collect());
    }
    let determined_vars: Vec<String> = variables.into_iter().filter(|var| !of_pin(var)).collect();
    pad_sets.edge_vars.insert(n.name.clone(), determined_vars);
    pad_sets
        .option_orient_rows
        .insert(n.name.clone(), orient_rows);
}

/// Via `n` held on its track, where it lands on one (`Via.on`).
fn on_its_track<S: Solver + Clone>(
    read: &Read,
    n: &Via,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    if n.on.as_option().is_none() {
        return Ok(());
    }
    // On the track's line, at or between its ends' x, the left one
    // first along the track's run.
    let Track {
        ends: (first, last),
        ..
    } = of(&read.tracks, &n.name);
    constraints.equal(
        &format!("{}.y", n.name),
        &format!("{first}.y"),
        &format!("{}: on the track of {first} and {last}", n.name),
        &names(&[&n.name, first]),
        "",
    )?;
    for (low, high, word) in [
        (first, &n.name, format!("no further left than {first}")),
        (&n.name, last, format!("no further right than {last}")),
    ] {
        let end = if low == first { first } else { last };
        constraints.add(
            &format!("{low}.x"),
            &format!("{high}.x"),
            0,
            &format!("{}: on its track, {word}", n.name),
            &names(&[&n.name, end]),
            "",
        )?;
    }
    Ok(())
}
