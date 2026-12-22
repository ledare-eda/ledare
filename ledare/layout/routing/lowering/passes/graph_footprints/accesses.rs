// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The native accesses: each landing within a child's checked site or clear
//! of it (`access_landing_site_containment`), and what the accesses' bounds
//! in their lanes read (`accesses_bounded`).

use constraints::{Chooses, Constraints};
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rows::Lanes;
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use metric::Solver;
use placing::{Region, Wide};
use reading::{Read, RowsHeld};
use results::{CutChoice, way};
use shapes::Shape;
use via_rows::{GuardedSiteChoice, OptionRows};

use super::pad_sets::Pads;
use super::site_fit::{
    encoded_key, max_diff_span, pad_box_on_layer, rect_bounds_for_footprint, round_out_region,
};
use super::withins::AccessOrientEndWithins;
use super::{Error, add};

/// Builds disjunctive containment-or-clearance options keeping an `access()`
/// landing via's `terminal_layer` pad `vp` either wholly inside one maximal
/// rectangle of checked child site `site` or strictly clear of `site` on
/// `side` (zero interior overlap), so the via never partially overhangs a
/// checked child site boundary.
#[allow(clippy::too_many_arguments)]
fn access_landing_options(
    access: &graph_rust_proto::ledare::routing::NativeAccess,
    side: AccessSide,
    site: &lowered_rows::SiteInfo,
    terminal_layer: &str,
    vp: Rect,
    frame: &str,
    frame_at: i128,
    row: &str,
    row_at: i128,
    grid: i128,
) -> Vec<Vec<Wide>> {
    let mut options: Vec<Vec<Wide>> = Vec::new();
    let Some(bounds) = site.region.bounds() else {
        return options;
    };
    let vx = format!("{}.x", access.landing);
    let vy = format!("{}.y", access.landing);
    let site_desc = site.describe(&access.pin, terminal_layer);
    let names = [
        access.name.as_str(),
        access.pin.as_str(),
        access.landing.as_str(),
    ];
    let fp = Region::of(&vp);
    let ceil_div = |n: i128| -floor_div_wide(-n, grid);

    // 1. Landing pad wholly inside one maximal rectangle of the site.
    for (j, r) in site.region.maximal_rectangles().iter().enumerate() {
        if let Some((lx, hx, ly, hy)) = rect_bounds_for_footprint(r, fp, frame_at, row_at, grid) {
            let tag = format!("{} landing inside site rectangle {}", access.landing, j + 1);
            options.push(vec![
                Wide::new(
                    frame,
                    &vx,
                    lx - frame_at,
                    &format!("{site_desc}: {tag} lower x"),
                    &names,
                ),
                Wide::new(
                    &vx,
                    frame,
                    frame_at - hx,
                    &format!("{site_desc}: {tag} upper x"),
                    &names,
                ),
                Wide::new(
                    row,
                    &vy,
                    ly - row_at,
                    &format!("{site_desc}: {tag} lower y"),
                    &names,
                ),
                Wide::new(
                    &vy,
                    row,
                    row_at - hy,
                    &format!("{site_desc}: {tag} upper y"),
                    &names,
                ),
            ]);
        }
    }

    // 2. Landing pad escaped strictly clear of `site.region` on `side`:
    //    compute the exact maximal empty rectangles of `R^2 \ site.region`
    //    using a 1 nm sentinel box around `bounds` (edges touching the sentinel
    //    remain unbounded). This uniformly covers escaping strictly clear of
    //    the entire site, stepped corners, C-shape cavities, and ring holes.
    if !matches!(side, AccessSide::DOWN | AccessSide::UP) {
        return options;
    }
    let outer = Rect::new(
        bounds.x0.saturating_sub(1),
        bounds.y0.saturating_sub(1),
        bounds.x1.saturating_add(1),
        bounds.y1.saturating_add(1),
    );
    let complement = site.region.complement_in(&outer);
    for r in complement.maximal_rectangles() {
        let lo_x = (r.x0 > outer.x0).then_some(r.x0);
        let hi_x = (r.x1 < outer.x1).then_some(r.x1);
        let lo_y = (r.y0 > outer.y0).then_some(r.y0);
        let hi_y = (r.y1 < outer.y1).then_some(r.y1);
        let matches_side = match side {
            AccessSide::DOWN => hi_y.is_some(),
            AccessSide::UP => lo_y.is_some(),
            _ => false,
        };
        if !matches_side
            || !lo_x.is_none_or(|x| x < bounds.x1)
            || !hi_x.is_none_or(|x| x > bounds.x0)
        {
            continue;
        }
        if let (Some(lx0), Some(hx1)) = (lo_x, hi_x) {
            let dx_lo = ceil_div(i128::from(lx0) - fp.x0 - frame_at);
            let dx_hi = ceil_div(frame_at - (i128::from(hx1) - fp.x1));
            if dx_lo + dx_hi > 0 {
                continue;
            }
        }
        if let (Some(ly0), Some(hy1)) = (lo_y, hi_y) {
            let dy_lo = ceil_div(i128::from(ly0) - fp.y0 - row_at);
            let dy_hi = ceil_div(row_at - (i128::from(hy1) - fp.y1));
            if dy_lo + dy_hi > 0 {
                continue;
            }
        }
        let mut edges = Vec::new();
        if let Some(lx0) = lo_x {
            edges.push(Wide::new(
                frame,
                &vx,
                i128::from(lx0) - fp.x0 - frame_at,
                &format!("{site_desc}: {} landing clear lower x", access.landing),
                &names,
            ));
        }
        if let Some(hx1) = hi_x {
            edges.push(Wide::new(
                &vx,
                frame,
                frame_at - (i128::from(hx1) - fp.x1),
                &format!("{site_desc}: {} landing clear upper x", access.landing),
                &names,
            ));
        }
        if let Some(ly0) = lo_y {
            edges.push(Wide::new(
                row,
                &vy,
                (i128::from(ly0) - fp.y0) - row_at,
                &format!("{site_desc}: {} landing clear above {ly0}", access.landing),
                &names,
            ));
        }
        if let Some(hy1) = hi_y {
            edges.push(Wide::new(
                &vy,
                row,
                row_at - (i128::from(hy1) - fp.y1),
                &format!("{site_desc}: {} landing clear below {hy1}", access.landing),
                &names,
            ));
        }
        options.push(edges);
    }
    options
}

/// Constrains every `access()` landing via on a checked child site so its
/// pin-layer pad either lands wholly inside a maximal rectangle of that site
/// or escapes strictly clear of the site on `access.side`, preventing partial
/// via-pad overhang against checked child site boundaries. For multi-orientation
/// access landing vias, jointly binds the via's `$pad.*` orientation rows with
/// its landing/escape position so every feasible pad orientation is considered
/// and always pinned to one concrete orientation even when escaping clear.
pub(super) fn access_landing_site_containment<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    access_end_withins: &AccessOrientEndWithins,
    option_rows: &mut OptionRows,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    if read.graph.accesses.is_empty() || read.pin_sites.is_empty() {
        return Ok(());
    }
    let grid = i128::from(read.tech.grid());
    let base_big = placing::big(&read.base_shapes);
    for access in &read.graph.accesses {
        let Some(site) = read.pin_sites.get(access.pin.as_str()) else {
            continue;
        };
        let Some(terminal) = read.terminals.get(access.pin.as_str()) else {
            continue;
        };
        let Some(side @ (AccessSide::UP | AccessSide::DOWN)) = access.side.as_known() else {
            continue;
        };
        let Some(bounds) = site.region.bounds() else {
            continue;
        };
        let v = access.landing.as_str();
        let frame = held_rows
            .pin_frames
            .get(access.pin.as_str())
            .map_or("$zero", String::as_str);
        let row = held_rows
            .pin_rows
            .get(access.pin.as_str())
            .map_or("$zero", String::as_str);
        let frame_at = i128::from(held_rows.rows_at.get(frame).copied().unwrap_or(0));
        let row_at = i128::from(held_rows.rows_at.get(row).copied().unwrap_or(0));
        let vy = format!("{v}.y");
        let site_desc = site.describe(&access.pin, &terminal.layer);
        let reason = format!(
            "{site_desc}: {v} access landing wholly inside site or strictly clear on escape"
        );
        let names = vec![access.name.clone(), access.pin.clone(), v.to_string()];

        let is_already_clear =
            |constraints: &mut Constraints<S>, vp: Rect| -> Result<bool, Error> {
                match side {
                    AccessSide::DOWN => Ok(constraints.holds(
                        &vy,
                        row,
                        row_at - (i128::from(bounds.y0) - i128::from(vp.y1)),
                    )?),
                    AccessSide::UP => Ok(constraints.holds(
                        row,
                        &vy,
                        (i128::from(bounds.y1) - i128::from(vp.y0)) - row_at,
                    )?),
                    _ => Ok(false),
                }
            };

        let orient_combos = |constraints: &mut Constraints<S>,
                             orients: &[Vec<Shape>],
                             orient_rows: &[Vec<Wide>],
                             end_rows: Option<&[Vec<Wide>]>,
                             bind_orient: bool|
         -> Result<Vec<Vec<Wide>>, Error> {
            let mut all_combos: Vec<Vec<Wide>> = Vec::new();
            for (o, shapes) in orients.iter().enumerate() {
                let Some(vp) = pad_box_on_layer(shapes, &terminal.layer).and_then(|r| r.rect())
                else {
                    continue;
                };
                let prefix_len = if bind_orient { orient_rows[o].len() } else { 0 }
                    + end_rows.map_or(0, |e| e[o].len());
                let land_combos = if is_already_clear(constraints, vp)? {
                    if prefix_len == 0 {
                        continue;
                    }
                    vec![Vec::new()]
                } else {
                    access_landing_options(
                        access,
                        side,
                        site,
                        &terminal.layer,
                        vp,
                        frame,
                        frame_at,
                        row,
                        row_at,
                        grid,
                    )
                };
                for land in land_combos {
                    let mut diffs = Vec::with_capacity(prefix_len + land.len());
                    if bind_orient {
                        diffs.extend(orient_rows[o].iter().cloned());
                    }
                    if let Some(end) = end_rows {
                        diffs.extend(end[o].iter().cloned());
                    }
                    diffs.extend(land);
                    all_combos.push(diffs);
                }
            }
            Ok(all_combos)
        };

        if let Some((choice, _)) = pad_sets.chosen_of.get(v) {
            if let Some(by_opt_orients) = pad_sets.option_orientations.get(v) {
                let orient_rows = pad_sets
                    .option_orient_rows
                    .get(v)
                    .expect("option orient rows");
                let end_rows = access_end_withins.choice.get(v);
                if choice.options.len() == 1 {
                    let orients = &by_opt_orients[0];
                    let combos = orient_combos(
                        constraints,
                        orients,
                        &orient_rows[0],
                        end_rows.map(|e| e[0].as_slice()),
                        orients.len() > 1,
                    )?;
                    if let [only] = combos.as_slice() {
                        for d in only {
                            add(constraints, d)?;
                        }
                    } else if !combos.is_empty() {
                        let big = base_big.max(max_diff_span(&combos) + 2 * grid).max(grid);
                        constraints.one_of(
                            &format!("access_site.{}", encoded_key(&[&access.name, v])),
                            Chooses::SiteRect,
                            &combos,
                            &reason,
                            &names,
                            big,
                            None,
                        )?;
                    }
                } else {
                    for (k, orients_k) in by_opt_orients.iter().enumerate() {
                        if choice.left_out.contains(&way(&choice.options[k]))
                            || option_rows
                                .dropped
                                .get(choice.name.as_str())
                                .is_some_and(|d| d.contains_key(&k))
                        {
                            continue;
                        }
                        let combos = orient_combos(
                            constraints,
                            orients_k,
                            &orient_rows[k],
                            end_rows.map(|e| e[k].as_slice()),
                            orients_k.len() > 1,
                        )?;
                        if let [only] = combos.as_slice() {
                            option_rows
                                .of(&vec![(choice.name.clone(), k)])
                                .extend(only.iter().cloned());
                        } else if !combos.is_empty() {
                            option_rows.site_choices.push(GuardedSiteChoice {
                                pick: vec![(choice.name.clone(), k)],
                                guard: None,
                                name: format!(
                                    "access_site.{}.{k}",
                                    encoded_key(&[&access.name, v])
                                ),
                                options: combos,
                                reason: reason.clone(),
                                names: names.clone(),
                            });
                        }
                    }
                }
            } else if let Some(opt_pads) = pad_sets.option_pads.get(v) {
                if choice.options.len() == 1 {
                    let Some(vp) =
                        pad_box_on_layer(&opt_pads[0], &terminal.layer).and_then(|r| r.rect())
                    else {
                        continue;
                    };
                    if is_already_clear(constraints, vp)? {
                        continue;
                    }
                    let combos = access_landing_options(
                        access,
                        side,
                        site,
                        &terminal.layer,
                        vp,
                        frame,
                        frame_at,
                        row,
                        row_at,
                        grid,
                    );
                    if let [only] = combos.as_slice() {
                        for d in only {
                            add(constraints, d)?;
                        }
                    } else if !combos.is_empty() {
                        let big = base_big.max(max_diff_span(&combos) + 2 * grid).max(grid);
                        constraints.one_of(
                            &format!("access_site.{}", encoded_key(&[&access.name, v])),
                            Chooses::SiteRect,
                            &combos,
                            &reason,
                            &names,
                            big,
                            None,
                        )?;
                    }
                } else {
                    for (k, shapes) in opt_pads.iter().enumerate() {
                        if choice.left_out.contains(&way(&choice.options[k]))
                            || option_rows
                                .dropped
                                .get(choice.name.as_str())
                                .is_some_and(|d| d.contains_key(&k))
                        {
                            continue;
                        }
                        let Some(vp) =
                            pad_box_on_layer(shapes, &terminal.layer).and_then(|r| r.rect())
                        else {
                            continue;
                        };
                        if is_already_clear(constraints, vp)? {
                            continue;
                        }
                        let combos = access_landing_options(
                            access,
                            side,
                            site,
                            &terminal.layer,
                            vp,
                            frame,
                            frame_at,
                            row,
                            row_at,
                            grid,
                        );
                        if let [only] = combos.as_slice() {
                            option_rows
                                .of(&vec![(choice.name.clone(), k)])
                                .extend(only.iter().cloned());
                        } else if !combos.is_empty() {
                            option_rows.site_choices.push(GuardedSiteChoice {
                                pick: vec![(choice.name.clone(), k)],
                                guard: None,
                                name: format!(
                                    "access_site.{}.{k}",
                                    encoded_key(&[&access.name, v])
                                ),
                                options: combos,
                                reason: reason.clone(),
                                names: names.clone(),
                            });
                        }
                    }
                }
            }
        } else if let Some(orients) = pad_sets.fixed_orient_pads.get(v) {
            let orient_rows = pad_sets
                .fixed_orient_rows
                .get(v)
                .expect("fixed orient rows");
            let end_rows = access_end_withins.fixed.get(v).map(Vec::as_slice);
            let combos = orient_combos(constraints, orients, orient_rows, end_rows, true)?;
            if let [only] = combos.as_slice() {
                for d in only {
                    add(constraints, d)?;
                }
            } else if !combos.is_empty() {
                let big = base_big.max(max_diff_span(&combos) + 2 * grid).max(grid);
                constraints.one_of(
                    &format!("access_site.{}", encoded_key(&[&access.name, v])),
                    Chooses::SiteRect,
                    &combos,
                    &reason,
                    &names,
                    big,
                    None,
                )?;
            }
        } else if let Some(own_shapes) = pad_sets.own.get(v) {
            let Some(vp) = pad_box_on_layer(own_shapes, &terminal.layer).and_then(|r| r.rect())
            else {
                continue;
            };
            if is_already_clear(constraints, vp)? {
                continue;
            }
            let combos = access_landing_options(
                access,
                side,
                site,
                &terminal.layer,
                vp,
                frame,
                frame_at,
                row,
                row_at,
                grid,
            );
            if let [only] = combos.as_slice() {
                for d in only {
                    add(constraints, d)?;
                }
            } else if !combos.is_empty() {
                let big = base_big.max(max_diff_span(&combos) + 2 * grid).max(grid);
                constraints.one_of(
                    &format!("access_site.{}", encoded_key(&[&access.name, v])),
                    Chooses::SiteRect,
                    &combos,
                    &reason,
                    &names,
                    big,
                    None,
                )?;
            }
        }
    }
    Ok(())
}

/// The accesses whose cuts the solve chooses, with their choices; and what
/// the accesses' bounds by native metal in their lanes read
/// (`graph_rows::Lanes`).
pub(super) fn accesses_bounded<'a>(
    read: &'a Read,
    held_rows: &'a RowsHeld,
    pad_sets: &Pads,
) -> (Ordered<String, Vec<CutChoice>>, Lanes<'a>) {
    // What is drawn before the routing, by layer, in its order.
    let mut drawn_by_layer: Ordered<String, Vec<Shape>> = Ordered::new();
    for shape in &read.base_shapes {
        drawn_by_layer
            .setdefault(shape.layer.clone(), Vec::new)
            .push(shape.clone());
    }
    // The accesses whose landing, or the vias of whose envelope, the solve
    // chooses the cuts of, with every such choice: their bounds are by
    // option (`site_picks`).
    let mut access_choice: Ordered<String, Vec<CutChoice>> = Ordered::new();
    for access in &read.graph.accesses {
        let mut at: Vec<&str> = vec![&access.landing, &access.pin];
        at.extend(access.envelope.iter().map(String::as_str));
        let found = pad_sets.choices_at(&at);
        if !found.is_empty() {
            access_choice.insert(access.name.clone(), found);
        }
    }
    // Multi-orientation pad alternatives on nonrectangular access pins,
    // matching `nonrectangular_window`'s grid-rounded `$pad.*` boxes so
    // `access_lane` sees all orientations that the solver may pick at a pin.
    let grid = i128::from(read.tech.grid());
    let mut pin_orient_alts: Ordered<(String, Rect), Vec<Rect>> = Ordered::new();
    for access in &read.graph.accesses {
        let pin = &access.pin;
        let Some(term) = read.terminals.get(pin.as_str()) else {
            continue;
        };
        if read.nonrectangular_site(pin).is_none() {
            continue;
        }
        let fixed_rects: Vec<Rect> = pad_sets
            .fixed_caps(pin)
            .filter(|s| s.layer == term.layer)
            .map(|s| s.rect)
            .collect();
        let mut record = |orients: &[Vec<Shape>]| {
            if orients.len() <= 1 {
                return;
            }
            let Some(raw0) = pad_box_on_layer(&orients[0], &term.layer).and_then(|r| r.rect())
            else {
                return;
            };
            if fixed_rects.contains(&raw0) {
                return;
            }
            let mut alts: Vec<Rect> = Vec::with_capacity(orients.len());
            for shapes in orients {
                if let Some(rounded) = pad_box_on_layer(shapes, &term.layer)
                    .map(|r| round_out_region(r, grid))
                    .and_then(|r| r.rect())
                    && !alts.contains(&rounded)
                {
                    alts.push(rounded);
                }
            }
            if alts.len() > 1 {
                pin_orient_alts.insert((pin.clone(), raw0), alts);
            }
        };
        for v in pad_sets
            .fixed_orient_at
            .get(pin.as_str())
            .map_or(&[][..], Vec::as_slice)
        {
            if pad_sets
                .orient_layers
                .get(v.as_str())
                .is_some_and(|ls| ls.contains(&term.layer))
                && let Some(orients) = pad_sets.fixed_orient_pads.get(v.as_str())
            {
                record(orients);
            }
        }
        for v in pad_sets
            .choice_at
            .get(pin.as_str())
            .map_or(&[][..], Vec::as_slice)
        {
            if pad_sets
                .orient_layers
                .get(v.as_str())
                .is_some_and(|ls| ls.contains(&term.layer))
                && let Some(by_opt) = pad_sets.option_orientations.get(v.as_str())
            {
                for orients_k in by_opt {
                    record(orients_k);
                }
            }
        }
    }
    // The shapes and pins as placed, which the accesses' bounds read, for
    // the room too, after the single-cut pass moves them with its rows.
    // For multi-orientation `access()` landing vias, include all feasible
    // orientations on `orient_layers` so lane obstacle clearance covers every
    // orientation the solver may select.
    let mut lane_caps = pad_sets.caps.clone();
    for access in &read.graph.accesses {
        let v = access.landing.as_str();
        if let Some(layers) = pad_sets.orient_layers.get(v)
            && let Some(orients) = pad_sets.fixed_orient_pads.get(v)
            && orients.len() > 1
            && let Some(entry) = lane_caps.get_mut(v)
        {
            for shapes in &orients[1..] {
                entry.extend(shapes.iter().filter(|s| layers.contains(&s.layer)).cloned());
            }
        }
    }
    let lanes = Lanes {
        tech: read.tech,
        graph: &read.graph,
        nodes: &read.nodes,
        caps: lane_caps,
        access_choice: access_choice.clone(),
        placed_shapes: &read.base_shapes,
        placed_terminals: read.terminals.clone(),
        pin_sites: read.pin_sites.clone(),
        pin_orient_alts,
        drawn_by_layer,
        spaced: &read.spaced,
        shape_rows: &held_rows.shape_rows,
        shape_tops: &held_rows.shape_tops,
        shape_frames: &held_rows.shape_frames,
        pin_frames: &held_rows.pin_frames,
        pin_rows: &held_rows.pin_rows,
        rows_at: &held_rows.rows_at,
    };
    (access_choice, lanes)
}
