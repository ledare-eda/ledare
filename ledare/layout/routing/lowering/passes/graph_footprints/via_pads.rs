// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each via's pads, by the ways and the options of its cuts and by the ways
//! that a pad may run at its pin (`via_pads`), and where they stand: as
//! footprints, at the nodes that hold them, and at its pin, its junction or
//! its track (`via_placed`).

use std::collections::BTreeSet;

use constraints::Constraints;
use devices::primitives::{self, Stack};
use exact::Ordered;
use geometry::Rect;
use graph_rows::{Track, landing_layer};
use graph_rust_proto::ledare::routing::{Segment, Via};
use metric::Solver;
use placing::{Footprint, Region, Wide};
use proofs::um;
use reading::Read;
use results::{Way, way};
use shapes::Shape;
use via_rows::OptionRows;

use super::drawable::{pads_drawable_as, pads_held, regions_held};
use super::pad_sets::{Padded, Pads};
use super::site_fit::{pad_box_on_layer, rect_bounds_for_footprint, round_out_region};
use super::{Error, add, names, of};

/// A via's pads as the rules draw them, of no known source
/// (`Shape::new`).
fn shapes_of(drawn: Vec<devices::Shape>) -> Vec<Shape> {
    drawn
        .into_iter()
        .map(|s| Shape::new(&s.layer, s.rect, &s.net))
        .collect()
}

/// A via's pads, the layer of the native pin whose landing it sizes, and
/// the regions that its cuts fill with arrays.
type ViaPads = (Vec<Shape>, Option<String>, Ordered<String, widths::Region>);

/// Via `n`'s pads, its first option's where the solve chooses its cuts,
/// with its pads for each of the kind's ways and by option (`pad_sets`);
/// the layer of the native pin whose landing it sizes, if it does; and the
/// regions that its cuts fill with arrays.
pub(super) fn via_pads(
    read: &Read,
    pad_sets: &mut Pads,
    n: &Via,
    padded: &Padded,
) -> Result<ViaPads, Error> {
    let tech = read.tech;
    let alias = of(&read.alias, &n.name);
    let net = of(&read.nets, &n.name);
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
    let meeting: &[Segment] = read.incident.get(alias.as_str()).map_or(&[], Vec::as_slice);
    landed.extend(meeting.iter().map(|s| s.layer.clone()));
    let sized = padded.sized_landings.get(n.name.as_str()).cloned();
    if let Some(sized) = &sized {
        landed.remove(sized);
    }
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
    let landed: Vec<String> = landed.into_iter().collect();
    // Track participating pin constraints independently per conductor layer so
    // a via standing directly at an upper-layer terminal while also serving as
    // an `access()` landing from a lower-layer checked site evaluates pad
    // orientations on both layers independently.
    let direct_pin =
        n.at.as_deref()
            .filter(|at| read.terminals.contains_key(*at));
    let mut participating_pins: Vec<(&Shape, Option<Vec<Rect>>, bool)> = Vec::new();
    if let Some(at) = direct_pin
        && let Some(pin) = read.terminals.get(at)
    {
        let cover = read
            .nonrectangular_site(at)
            .map(|site| site.region.maximal_rectangles());
        participating_pins.push((pin, cover, false));
    }
    for acc in &read.graph.accesses {
        if acc.landing != n.name
            || Some(acc.pin.as_str()) == direct_pin
            || !read.pin_sites.contains_key(acc.pin.as_str())
        {
            continue;
        }
        let Some(pin) = read.terminals.get(acc.pin.as_str()) else {
            continue;
        };
        if participating_pins
            .iter()
            .any(|(existing, _, _)| existing.layer == pin.layer)
        {
            continue;
        }
        let cover = read
            .nonrectangular_site(acc.pin.as_str())
            .map(|site| site.region.maximal_rectangles());
        participating_pins.push((pin, cover, true));
    }
    let grid = i128::from(tech.grid());
    // Each way's feasible pad orientations, one cut or two along either axis:
    // evaluate each participating pin layer independently and take the
    // Cartesian product of feasible orientations across layers (usually 1 or 2,
    // at most 4 when two overlying checked sites both admit two orientations).
    let drawn_orientations = |regions: &Ordered<String, Region>| -> Result<Vec<Vec<Shape>>, Error> {
        let regions = regions_held(n, regions)?;
        pads_held(tech, n, &regions, around)?;
        let draw = |horizontal: primitives::Horizontal| -> Result<Vec<Shape>, Error> {
            pads_drawable_as(tech, n, &regions, around, &horizontal)?;
            let stack = Stack {
                horizontal,
                landed: landed.clone(),
                regions: regions.clone(),
                around: around.cloned().unwrap_or_default(),
                ..Stack::default()
            };
            Ok(shapes_of(primitives::via(
                tech, &n.bottom, &n.top, 0, 0, net, &stack,
            )?))
        };
        let pads = draw(Vec::new())?;
        if participating_pins.is_empty() {
            return Ok(vec![pads]);
        }
        let mut per_layer_turns: Vec<(&str, Vec<bool>)> = Vec::new();
        for (pin, nonrect_cover, is_access_pin) in &participating_pins {
            let turned = vec![(
                pin.layer.clone(),
                !primitives::default_horizontal(tech, &pin.layer),
            )];
            let pads_distinct = |along: &[Shape]| match (
                pad_box_on_layer(&pads, &pin.layer),
                pad_box_on_layer(along, &pin.layer),
            ) {
                (Some(a), Some(b)) => round_out_region(a, grid) != round_out_region(b, grid),
                _ => false,
            };
            let flags: Vec<bool> = match nonrect_cover {
                None => {
                    if fits_pin(&pads, pin) {
                        vec![false]
                    } else {
                        let along = draw(turned)?;
                        if fits_pin(&along, pin) {
                            if *is_access_pin && pads_distinct(&along) {
                                vec![false, true]
                            } else {
                                vec![true]
                            }
                        } else {
                            vec![false]
                        }
                    }
                }
                Some(rects) => {
                    let along = draw(turned)?;
                    let def_fits = fits_pin_region(&pads, pin, rects, grid);
                    let rot_fits = fits_pin_region(&along, pin, rects, grid);
                    let distinct = pads_distinct(&along);
                    match (def_fits, rot_fits) {
                        (true, true) if distinct => vec![false, true],
                        (false, true) if *is_access_pin && distinct => vec![false, true],
                        (true, _) => vec![false],
                        (false, true) => vec![true],
                        (false, false) => vec![false],
                    }
                }
            };
            per_layer_turns.push((pin.layer.as_str(), flags));
        }
        let mut combos: Vec<primitives::Horizontal> = vec![Vec::new()];
        for (layer, flags) in per_layer_turns {
            let mut next = Vec::with_capacity(combos.len() * flags.len());
            for combo in &combos {
                for &turn in &flags {
                    let mut entry = combo.clone();
                    if turn {
                        entry.push((
                            layer.to_string(),
                            !primitives::default_horizontal(tech, layer),
                        ));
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
                out.push(draw(combo)?);
            }
        }
        Ok(out)
    };
    let varying_layers_in = |sets: &[&[Vec<Shape>]]| -> Vec<String> {
        let mut varying = Vec::new();
        for (pin, _, _) in &participating_pins {
            let differs = sets.iter().any(|orients| {
                if orients.len() <= 1 {
                    return false;
                }
                let first =
                    pad_box_on_layer(&orients[0], &pin.layer).map(|r| round_out_region(r, grid));
                orients[1..].iter().any(|shapes| {
                    pad_box_on_layer(shapes, &pin.layer).map(|r| round_out_region(r, grid)) != first
                })
            });
            if differs {
                varying.push(pin.layer.clone());
            }
        }
        varying
    };
    let base_orients = drawn_orientations(&regions)?;
    let mut pads = base_orients[0].clone();
    if let Some((choice, mine)) = pad_sets.chosen_of.get(n.name.as_str()).cloned() {
        // Its pads for each of the kind's ways, one cut or two along either
        // axis, whatever its options, which name the ways.
        let mut way_orients: Ordered<Way, Vec<Vec<Shape>>> = Ordered::new();
        way_orients.insert(Way::One, base_orients);
        let mut inside: Ordered<Way, Option<Region>> = Ordered::new();
        inside.insert(Way::One, None);
        for axis in [Way::X, Way::Y] {
            let mut axes: Ordered<String, Way> = Ordered::new();
            for cut in &mine {
                axes.insert(cut.clone(), axis);
            }
            let at = n.at.as_deref();
            let mut squares: Ordered<String, Vec<Region>> = Ordered::new();
            if let Some(at) = at.filter(|at| padded.within.contains_key(*at)) {
                squares.insert(at.to_string(), Vec::new());
            }
            via_rows::within_two(tech, n, &read.terminals, &axes, &mut squares)?;
            let square = at
                .and_then(|at| squares.get(at))
                .and_then(|found| found.first())
                .copied();
            inside.insert(axis, square);
            let two = via_rows::two_cuts(tech, n, &regions, &axes, around)?;
            way_orients.insert(axis, drawn_orientations(&two)?);
        }
        let all_way_slices: Vec<&[Vec<Shape>]> =
            way_orients.iter().map(|(_, os)| os.as_slice()).collect();
        let varying_layers = varying_layers_in(&all_way_slices);
        let mut ways: Ordered<Way, Vec<Shape>> = Ordered::new();
        for (w, orients) in way_orients.iter() {
            if orients.len() == 1 {
                ways.insert(*w, orients[0].clone());
            } else {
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
                ways.insert(*w, combined);
            }
        }
        let by_option_orients: Vec<Vec<Vec<Shape>>> = choice
            .options
            .iter()
            .map(|o| way_orients.get(&way(o)).expect("a way's pads").clone())
            .collect();
        let by_option: Vec<Vec<Shape>> = by_option_orients.iter().map(|os| os[0].clone()).collect();
        let within: Vec<Option<Region>> = choice
            .options
            .iter()
            .map(|o| *inside.get(&way(o)).expect("a way's square"))
            .collect();
        pads = by_option[0].clone();
        if by_option_orients.iter().any(|os| os.len() > 1) {
            let opt_slices: Vec<&[Vec<Shape>]> =
                by_option_orients.iter().map(Vec::as_slice).collect();
            let opt_varying = varying_layers_in(&opt_slices);
            pad_sets
                .option_orientations
                .insert(n.name.clone(), by_option_orients);
            pad_sets.orient_layers.insert(n.name.clone(), opt_varying);
        }
        pad_sets.kind_pads.insert(n.name.clone(), ways);
        pad_sets.option_pads.insert(n.name.clone(), by_option);
        pad_sets.option_within.insert(n.name.clone(), within);
    } else if base_orients.len() > 1 {
        let varying = varying_layers_in(&[base_orients.as_slice()]);
        pad_sets
            .fixed_orient_pads
            .insert(n.name.clone(), base_orients);
        pad_sets.orient_layers.insert(n.name.clone(), varying);
    }
    Ok((pads, sized, regions))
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

/// Via `n`'s `pads` as footprints and at the nodes that hold them, by
/// option where the solve chooses its cuts, at its pin or junction and on
/// its track; and why its pads are as wide as they are, and whether a
/// landing's pad meets its pin's native area.
#[allow(clippy::too_many_arguments)]
pub(super) fn via_placed<S: Solver + Clone>(
    read: &mut Read,
    pad_sets: &mut Pads,
    n: &Via,
    pads: Vec<Shape>,
    sized: Option<String>,
    stated_regions: &Ordered<String, widths::Region>,
    constraints: &mut Constraints<S>,
    footprints: &mut Vec<Footprint>,
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    let tech = read.tech;
    let alias = of(&read.alias, &n.name).clone();
    let net = of(&read.nets, &n.name).clone();
    if !stated_regions.is_empty() {
        // Its arrays' pads, which a width makes, as a conflict says.
        let across = stated_regions
            .iter()
            .map(|(_, r)| (r.x1 - r.x0).max(r.y1 - r.y0))
            .max()
            .expect("a region");
        let why = format!(
            "its cuts arrays, its pads up to {} um across by {}",
            um(across),
            widths::named(&read.graph.widths, &net)
        );
        read.widened_by.insert(n.name.clone(), why);
        if let Some(at) = n.at.as_deref()
            && let Some(terminal) = read.terminals.get(at)
            && stated_regions.iter().any(|(cut, _)| {
                tech.connects(cut)
                    .is_ok_and(|layers| layers.iter().any(|l| l == &terminal.layer))
            })
        {
            pad_sets.array_at.insert(at.to_string());
        }
    }
    if let Some(sized) = &sized {
        let mut meets = false;
        for s in pads.iter().filter(|s| s.layer == *sized) {
            let need = tech.area(sized)?;
            if need <= 0 || area(&s.rect) >= need.unsigned_abs().into() {
                meets = true;
                break;
            }
        }
        if meets {
            read.native_area.insert((alias.clone(), sized.clone()));
        }
    }
    let chosen = pad_sets.chosen_of.get(n.name.as_str()).cloned();
    let mut is_fixed_orient = false;
    if let Some((choice, _)) = &chosen {
        pad_sets
            .choice_at
            .setdefault(n.name.clone(), Vec::new)
            .push(n.name.clone());
        if let Some(at) = &n.at {
            pad_sets
                .choice_at
                .setdefault(at.clone(), Vec::new)
                .push(n.name.clone());
        }
        if let Some(by_opt_orients) = pad_sets.option_orientations.get(n.name.as_str()).cloned() {
            let mut flat_options: Vec<Vec<Shape>> = Vec::new();
            let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(by_opt_orients.len());
            for orients in &by_opt_orients {
                let start = flat_options.len();
                flat_options.extend(orients.iter().cloned());
                ranges.push((start, orients.len()));
            }
            let (fps, variables, flat_rows) = via_rows::choice_footprints(
                &n.name,
                &net,
                &flat_options,
                &alias,
                tech.grid(),
                "pad",
            );
            let pin_prefixes: Vec<String> = pad_sets
                .orient_layers
                .get(n.name.as_str())
                .expect("orient layers")
                .iter()
                .map(|l| format!("$pad.{}.{l}.", n.name))
                .collect();
            let mut orient_rows: Vec<Vec<Vec<Wide>>> = Vec::with_capacity(ranges.len());
            let by = option_rows
                .by
                .get_mut(choice.name.as_str())
                .expect("a choice's options");
            for (k, &(start, len)) in ranges.iter().enumerate() {
                let slice = &flat_rows[start..start + len];
                if len == 1 {
                    by[k].extend(slice[0].iter().cloned());
                } else {
                    by[k].extend(via_rows::edge_bounds(slice));
                }
                let pin_only: Vec<Vec<Wide>> = slice
                    .iter()
                    .map(|rows| {
                        rows.iter()
                            .filter(|d| {
                                pin_prefixes
                                    .iter()
                                    .any(|p| d.before.starts_with(p) || d.after.starts_with(p))
                            })
                            .cloned()
                            .collect()
                    })
                    .collect();
                orient_rows.push(pin_only);
            }
            for difference in via_rows::edge_bounds(&flat_rows) {
                add(constraints, &difference)?;
            }
            let determined_vars: Vec<String> = variables
                .into_iter()
                .filter(|var| !pin_prefixes.iter().any(|p| var.starts_with(p)))
                .collect();
            footprints.extend(fps.iter().cloned());
            pad_sets.choice_fps.insert(n.name.clone(), fps);
            pad_sets.edge_vars.insert(n.name.clone(), determined_vars);
            pad_sets
                .option_orient_rows
                .insert(n.name.clone(), orient_rows);
        } else {
            let options = pad_sets
                .option_pads
                .get(n.name.as_str())
                .expect("a via's pads by option");
            let (fps, variables, rows) =
                via_rows::choice_footprints(&n.name, &net, options, &alias, tech.grid(), "pad");
            let by = option_rows
                .by
                .get_mut(choice.name.as_str())
                .expect("a choice's options");
            for (k, differences) in rows.iter().enumerate() {
                by[k].extend(differences.iter().cloned());
            }
            for difference in via_rows::edge_bounds(&rows) {
                add(constraints, &difference)?;
            }
            footprints.extend(fps.iter().cloned());
            pad_sets.choice_fps.insert(n.name.clone(), fps);
            pad_sets.edge_vars.insert(n.name.clone(), variables);
        }
    } else if let Some(orients) = pad_sets.fixed_orient_pads.get(n.name.as_str()).cloned() {
        is_fixed_orient = true;
        pad_sets
            .fixed_orient_at
            .setdefault(n.name.clone(), Vec::new)
            .push(n.name.clone());
        if let Some(at) = &n.at {
            pad_sets
                .fixed_orient_at
                .setdefault(at.clone(), Vec::new)
                .push(n.name.clone());
        }
        let (fps, _, rows) =
            via_rows::choice_footprints(&n.name, &net, &orients, &alias, tech.grid(), "pad");
        for difference in via_rows::edge_bounds(&rows) {
            add(constraints, &difference)?;
        }
        footprints.extend(fps.iter().cloned());
        pad_sets.fixed_orient_fps.insert(n.name.clone(), fps);
        pad_sets.fixed_orient_rows.insert(n.name.clone(), rows);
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
    if n.on.as_option().is_some() {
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
    }
    Ok(())
}
