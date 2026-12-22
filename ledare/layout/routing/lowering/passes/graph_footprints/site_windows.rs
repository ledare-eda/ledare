// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The window of a pin whose terminal is a child's checked site that isn't a
//! rectangle (`nonrectangular_window`): each footprint that lands on it
//! within one of the site's maximal rectangles, which the solve chooses with
//! the via's cuts and the way that its pads run.

use std::collections::BTreeSet;

use constraints::{Chooses, Constraints};
use exact::Ordered;
use geometry::Rect;
use metric::Solver;
use placing::{Footprint, Region, Wide};
use proofs::um;
use reading::{Read, RowsHeld};
use results::{Way, way};
use shapes::Shape;
use via_rows::{GuardedSiteChoice, OptionRows};

use super::pad_sets::Pads;
use super::site_fit::{
    encoded_key, max_diff_span, pad_box_on_layer, rect_bounds_for_footprint, round_out_region,
};
use super::withins::orient_end_withins;
use super::{Error, add};

/// Maximum number of maximal rectangles permitted in a single nonrectangular
/// site cover before refusing with an explicit budget-exhaustion diagnostic.
/// The cover is never truncated or relaxed to its bounding box.
pub const MAX_SITE_MAXIMAL_RECTS: usize = 64;

/// Maximum total number of site-rectangle choice options emitted across all
/// footprints at a single nonrectangular contact before refusing with an
/// explicit budget-exhaustion diagnostic.
pub const MAX_SITE_CONTAINMENT_OPTIONS: usize = 256;

fn site_way_label(w: Way) -> &'static str {
    match w {
        Way::X => "two cuts along x",
        Way::Y => "two cuts along y",
        Way::One => "single cut",
    }
}

fn site_budget_error(
    site_desc: &str,
    fp_width: i128,
    fp_height: i128,
    total_rects: usize,
    surviving_or_total_options: usize,
    limit_kind: &str,
    limit: usize,
) -> Error {
    Error::Budget(format!(
        "{site_desc}: nonrectangular site containment budget exhausted for {} um x {} um \
         ({fp_width} x {fp_height} nm) footprint: {total_rects} maximal rectangles \
         ({surviving_or_total_options} options) exceeds {limit_kind} limit of {limit} \
         (cover is never truncated or relaxed to bounding box)",
        um(fp_width),
        um(fp_height),
    ))
}

/// Constrains a single fixed footprint `fp` at nonrectangular pin `name` to lie
/// inside at least one maximal rectangle of `rects`. Emits 4 plain differences
/// when exactly one rectangle survives, or tight outer bounding differences
/// plus a `Constraints::one_of` (`Chooses::SiteRect`) choice when 2 or more
/// survive.
#[allow(clippy::too_many_arguments)]
fn constrain_fixed_footprint<S: Solver + Clone>(
    name: &str,
    layer: &str,
    site_desc: &str,
    rects: &[Rect],
    fp: Region,
    frame: &str,
    frame_at: i128,
    row: &str,
    row_at: i128,
    grid: i128,
    total_options: &mut usize,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    if rects.len() > MAX_SITE_MAXIMAL_RECTS {
        return Err(site_budget_error(
            site_desc,
            fp.width(),
            fp.height(),
            rects.len(),
            rects.len(),
            "maximal-rectangle cover",
            MAX_SITE_MAXIMAL_RECTS,
        ));
    }
    let mut surviving: Vec<(i128, i128, i128, i128)> = Vec::new();
    for r in rects {
        if let Some(bounds) = rect_bounds_for_footprint(r, fp, frame_at, row_at, grid) {
            surviving.push(bounds);
        }
    }
    if surviving.is_empty() {
        return Err(Error::Layout(format!(
            "{site_desc}: required {} um x {} um ({} x {} nm) footprint on {layer} fits no \
             maximal rectangle of the nonrectangular site ({} maximal rectangles)",
            um(fp.width()),
            um(fp.height()),
            fp.width(),
            fp.height(),
            rects.len(),
        )));
    }
    let make_diffs = |(low_x, high_x, low_y, high_y): (i128, i128, i128, i128), tag: &str| {
        vec![
            Wide::new(
                frame,
                &format!("{name}.x"),
                low_x - frame_at,
                &format!("{site_desc}: {tag} lower x"),
                &[name],
            ),
            Wide::new(
                &format!("{name}.x"),
                frame,
                frame_at - high_x,
                &format!("{site_desc}: {tag} upper x"),
                &[name],
            ),
            Wide::new(
                row,
                &format!("{name}.y"),
                low_y - row_at,
                &format!("{site_desc}: {tag} lower y"),
                &[name],
            ),
            Wide::new(
                &format!("{name}.y"),
                row,
                row_at - high_y,
                &format!("{site_desc}: {tag} upper y"),
                &[name],
            ),
        ]
    };
    if let [only] = surviving.as_slice() {
        for d in make_diffs(*only, "site containment") {
            add(constraints, &d)?;
        }
        return Ok(());
    }
    *total_options += surviving.len();
    if *total_options > MAX_SITE_CONTAINMENT_OPTIONS {
        return Err(site_budget_error(
            site_desc,
            fp.width(),
            fp.height(),
            rects.len(),
            *total_options,
            "site-containment options",
            MAX_SITE_CONTAINMENT_OPTIONS,
        ));
    }
    let min_lx = surviving.iter().map(|b| b.0).min().expect("surviving");
    let max_hx = surviving.iter().map(|b| b.1).max().expect("surviving");
    let min_ly = surviving.iter().map(|b| b.2).min().expect("surviving");
    let max_hy = surviving.iter().map(|b| b.3).max().expect("surviving");
    for d in make_diffs(
        (min_lx, max_hx, min_ly, max_hy),
        "site containment outer bounds",
    ) {
        add(constraints, &d)?;
    }
    let options: Vec<Vec<Wide>> = surviving
        .iter()
        .enumerate()
        .map(|(j, &b)| make_diffs(b, &format!("site rectangle {}", j + 1)))
        .collect();
    let span = (max_hx - min_lx).max(max_hy - min_ly);
    let big = (span + 2 * grid).max(grid);
    let choice_name = format!(
        "site_rect.{}.{}_{}_{}_{}",
        encoded_key(&[name]),
        fp.x0,
        fp.y0,
        fp.x1,
        fp.y1
    );
    let reason = format!(
        "{site_desc}: {} um x {} um footprint within a maximal rectangle of the site",
        um(fp.width()),
        um(fp.height()),
    );
    constraints.one_of(
        &choice_name,
        Chooses::SiteRect,
        &options,
        &reason,
        &[name.to_string()],
        big,
        None,
    )?;
    Ok(())
}

/// Exact nonrectangular site containment for pin `name` whose checked child
/// site `site` has a nonrectangular canonical region. Constrains each required
/// rectangular footprint at `name` separately (never collapsing distinct
/// footprints into their bounding box) and lets the solver choose via
/// construction, pad orientation, and landing rectangle jointly without
/// enumerating static pairs.
#[allow(clippy::too_many_arguments)]
pub(super) fn nonrectangular_window<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    name: &str,
    terminal: &Shape,
    site: &lowered_rows::SiteInfo,
    outward: Option<&str>,
    pad_sets: &Pads,
    within: &Ordered<String, Vec<Region>>,
    exported: &BTreeSet<String>,
    dry: bool,
    handled_withins: &mut BTreeSet<usize>,
    option_rows: &mut OptionRows,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    let tech = read.tech;
    let pads = pad_sets.caps.get(name).expect("a node's pads");
    if !exported.contains(name) && !pads.iter().any(|s| s.layer == terminal.layer) {
        return Err(Error::Layout(format!(
            "{name}: terminal has no incident segment or via on its layer"
        )));
    }
    let rects = site.region.maximal_rectangles();
    let site_desc = site.describe(name, &terminal.layer);
    let frame = held_rows
        .pin_frames
        .get(name)
        .map_or("$zero", String::as_str);
    let row = held_rows.pin_rows.get(name).map_or("$zero", String::as_str);
    let frame_at = i128::from(held_rows.rows_at.get(frame).copied().unwrap_or(0));
    let row_at = i128::from(held_rows.rows_at.get(row).copied().unwrap_or(0));
    let grid = i128::from(tech.grid());
    let mut total_options: usize = 0;

    let make_edge_diffs = |v: &str, fp_vars: &Footprint, r: &Rect, tag: &str| {
        vec![
            Wide::new(
                frame,
                &fp_vars.x0.variable,
                i128::from(r.x0) - frame_at - fp_vars.x0.offset,
                &format!("{site_desc}: {v} {tag} lower x"),
                &[name, v],
            ),
            Wide::new(
                &fp_vars.x1.variable,
                frame,
                frame_at - i128::from(r.x1) + fp_vars.x1.offset,
                &format!("{site_desc}: {v} {tag} upper x"),
                &[name, v],
            ),
            Wide::new(
                row,
                &fp_vars.y0.variable,
                i128::from(r.y0) - row_at - fp_vars.y0.offset,
                &format!("{site_desc}: {v} {tag} lower y"),
                &[name, v],
            ),
            Wide::new(
                &fp_vars.y1.variable,
                row,
                row_at - i128::from(r.y1) + fp_vars.y1.offset,
                &format!("{site_desc}: {v} {tag} upper y"),
                &[name, v],
            ),
        ]
    };

    // 1. Fixed footprints at this contact (each constrained separately, never
    //    merged into a bounding box; deduplicated only when identical).
    let mut fixed: Vec<Region> = Vec::new();
    let mut push_fixed = |fp: Region| {
        if !fixed.contains(&fp) {
            fixed.push(fp);
        }
    };
    for s in pad_sets
        .fixed_caps(name)
        .filter(|s| s.layer == terminal.layer)
    {
        let mut r = Region::of(&s.rect);
        // A continuation segment leaves its anchor pin in `outward`
        // direction; do not shrink the landing window against the
        // outward half of the cap so short strips (`w/2 <= d < w`,
        // including `d = w/2` with inset 0) stay feasible.
        match outward {
            Some("right") => r.x1 = r.x1.min(0),
            Some("left") => r.x0 = r.x0.max(0),
            Some("up") => r.y1 = r.y1.min(0),
            Some("down") => r.y0 = r.y0.max(0),
            _ => {}
        }
        push_fixed(r);
    }
    for &w in within.get(name).into_iter().flatten() {
        push_fixed(w);
    }

    let mut any_dynamic_on_layer = false;

    // 1b. Non-choice vias with multiple feasible pad orientations on this site:
    //     select `(orientation, maximal_rect)` jointly via `Constraints::one_of`
    //     so both the single-cut pass and draw replay check cleanly with no
    //     transient auxiliary variables.
    for v in pad_sets
        .fixed_orient_at
        .get(name)
        .map_or(&[][..], Vec::as_slice)
    {
        let orients = pad_sets
            .fixed_orient_pads
            .get(v.as_str())
            .expect("fixed orient pads");
        let orient_rows = pad_sets
            .fixed_orient_rows
            .get(v.as_str())
            .expect("fixed orient rows");
        let Some(fp_vars) = pad_sets
            .fixed_orient_fps
            .get(v.as_str())
            .expect("fixed orient footprints")
            .iter()
            .find(|f| f.layer == terminal.layer)
        else {
            continue;
        };
        any_dynamic_on_layer = true;
        let first_box = pad_box_on_layer(&orients[0], &terminal.layer)
            .map(|r| round_out_region(r, grid))
            .expect("pad on pin layer");
        if rects.len() > MAX_SITE_MAXIMAL_RECTS {
            return Err(site_budget_error(
                &site_desc,
                first_box.width(),
                first_box.height(),
                rects.len(),
                rects.len(),
                "maximal-rectangle cover",
                MAX_SITE_MAXIMAL_RECTS,
            ));
        }
        let mut by_within: Ordered<usize, (String, Vec<Vec<Wide>>)> = Ordered::new();
        let mut orient_end: Vec<Vec<Wide>> = Vec::with_capacity(orients.len());
        for shapes in orients {
            let found = orient_end_withins(read, held_rows, v, shapes, dry, handled_withins)?;
            let mut flat = Vec::new();
            for (idx, wname, diffs) in found {
                flat.extend(diffs.iter().cloned());
                by_within
                    .setdefault(idx, || (wname, Vec::new()))
                    .1
                    .push(diffs);
            }
            orient_end.push(flat);
        }
        for (_, (wname, per_orient)) in by_within.iter() {
            for d in via_rows::edge_bounds(per_orient) {
                constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, wname)?;
            }
        }
        let mut surviving_rects: Vec<Rect> = Vec::new();
        let mut options: Vec<Vec<Wide>> = Vec::new();
        for (o, shapes) in orients.iter().enumerate() {
            let fp_grid = round_out_region(
                pad_box_on_layer(shapes, &terminal.layer).expect("pad on pin layer"),
                grid,
            );
            for (j, r) in rects.iter().enumerate() {
                if rect_bounds_for_footprint(r, fp_grid, frame_at, row_at, grid).is_some() {
                    if !surviving_rects.contains(r) {
                        surviving_rects.push(*r);
                    }
                    let mut diffs = orient_rows[o].clone();
                    diffs.extend(orient_end[o].iter().cloned());
                    diffs.extend(make_edge_diffs(
                        v,
                        fp_vars,
                        r,
                        &format!("site orientation {} rectangle {}", o + 1, j + 1),
                    ));
                    options.push(diffs);
                }
            }
        }
        if options.is_empty() {
            return Err(Error::Layout(format!(
                "{site_desc}: required {} um x {} um ({} x {} nm) footprint on {} fits no \
                 maximal rectangle of the nonrectangular site ({} maximal rectangles)",
                um(first_box.width()),
                um(first_box.height()),
                first_box.width(),
                first_box.height(),
                terminal.layer,
                rects.len(),
            )));
        }
        if let [only] = options.as_slice() {
            for d in only {
                add(constraints, d)?;
            }
        } else {
            total_options += options.len();
            if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                return Err(site_budget_error(
                    &site_desc,
                    first_box.width(),
                    first_box.height(),
                    rects.len(),
                    total_options,
                    "site-containment options",
                    MAX_SITE_CONTAINMENT_OPTIONS,
                ));
            }
            let outer = Rect::bounding(surviving_rects.iter().copied()).expect("surviving rects");
            for d in make_edge_diffs(v, fp_vars, &outer, "site containment outer bounds") {
                add(constraints, &d)?;
            }
            let outer_span = (i128::from(outer.x1) - i128::from(outer.x0))
                .max(i128::from(outer.y1) - i128::from(outer.y0));
            let big = (outer_span.max(max_diff_span(&options)) + 2 * grid).max(grid);
            let reason = format!(
                "{site_desc}: {v} pad orientation and placement within a maximal rectangle of \
                 the site"
            );
            constraints.one_of(
                &format!("site_pad.{}", encoded_key(&[name, v])),
                Chooses::SiteRect,
                &options,
                &reason,
                &[name.to_string(), v.clone()],
                big,
                None,
            )?;
        }
    }

    // 2. Choice vias landing at this contact.
    let choice_vias = pad_sets.choice_at.get(name).map_or(&[][..], Vec::as_slice);
    for v in choice_vias {
        let (choice, _) = pad_sets.chosen_of.get(v.as_str()).expect("a via's choice");
        if let Some(by_opt_orients) = pad_sets.option_orientations.get(v.as_str()) {
            let Some(fp_vars) = pad_sets
                .choice_fps
                .get(v.as_str())
                .expect("choice footprints")
                .iter()
                .find(|f| f.layer == terminal.layer)
            else {
                continue;
            };
            any_dynamic_on_layer = true;
            let orient_rows = pad_sets
                .option_orient_rows
                .get(v.as_str())
                .expect("option orient rows");
            let first_box = pad_box_on_layer(&by_opt_orients[0][0], &terminal.layer)
                .map(|r| round_out_region(r, grid))
                .expect("pad on pin layer");
            if rects.len() > MAX_SITE_MAXIMAL_RECTS {
                return Err(site_budget_error(
                    &site_desc,
                    first_box.width(),
                    first_box.height(),
                    rects.len(),
                    rects.len(),
                    "maximal-rectangle cover",
                    MAX_SITE_MAXIMAL_RECTS,
                ));
            }
            let mut by_within: Ordered<usize, (String, Vec<Vec<Wide>>)> = Ordered::new();
            let mut orient_end: Vec<Vec<Vec<Wide>>> = Vec::with_capacity(by_opt_orients.len());
            for orients_k in by_opt_orients {
                let mut per_k = Vec::with_capacity(orients_k.len());
                for shapes in orients_k {
                    let found =
                        orient_end_withins(read, held_rows, v, shapes, dry, handled_withins)?;
                    let mut flat = Vec::new();
                    for (idx, wname, diffs) in found {
                        flat.extend(diffs.iter().cloned());
                        by_within
                            .setdefault(idx, || (wname, Vec::new()))
                            .1
                            .push(diffs);
                    }
                    per_k.push(flat);
                }
                orient_end.push(per_k);
            }
            for (_, (wname, per_orient)) in by_within.iter() {
                for d in via_rows::edge_bounds(per_orient) {
                    constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, wname)?;
                }
            }
            if choice.options.len() == 1 {
                let orients = &by_opt_orients[0];
                let mut surviving_rects: Vec<Rect> = Vec::new();
                let mut options: Vec<Vec<Wide>> = Vec::new();
                for (o, shapes) in orients.iter().enumerate() {
                    let fp_grid = round_out_region(
                        pad_box_on_layer(shapes, &terminal.layer).expect("pad on pin layer"),
                        grid,
                    );
                    for (j, r) in rects.iter().enumerate() {
                        if rect_bounds_for_footprint(r, fp_grid, frame_at, row_at, grid).is_some() {
                            if !surviving_rects.contains(r) {
                                surviving_rects.push(*r);
                            }
                            let mut diffs = if orients.len() > 1 {
                                orient_rows[0][o].clone()
                            } else {
                                Vec::new()
                            };
                            diffs.extend(orient_end[0][o].iter().cloned());
                            diffs.extend(make_edge_diffs(
                                v,
                                fp_vars,
                                r,
                                &format!("site orientation {} rectangle {}", o + 1, j + 1),
                            ));
                            options.push(diffs);
                        }
                    }
                }
                if options.is_empty() {
                    let raw =
                        pad_box_on_layer(&orients[0], &terminal.layer).expect("pad on pin layer");
                    let w_label = site_way_label(way(&choice.options[0]));
                    option_rows.drop(
                        &vec![(choice.name.clone(), 0)],
                        &format!(
                            "{site_desc}: {w_label} ({} um x {} um / {} x {} nm) fits no \
                             maximal rectangle of the nonrectangular site",
                            um(raw.width()),
                            um(raw.height()),
                            raw.width(),
                            raw.height(),
                        ),
                    );
                } else if let [only] = options.as_slice() {
                    for d in only {
                        add(constraints, d)?;
                    }
                } else {
                    total_options += options.len();
                    if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                        return Err(site_budget_error(
                            &site_desc,
                            first_box.width(),
                            first_box.height(),
                            rects.len(),
                            total_options,
                            "site-containment options",
                            MAX_SITE_CONTAINMENT_OPTIONS,
                        ));
                    }
                    let outer =
                        Rect::bounding(surviving_rects.iter().copied()).expect("surviving rects");
                    for d in make_edge_diffs(v, fp_vars, &outer, "site containment outer bounds") {
                        add(constraints, &d)?;
                    }
                    let outer_span = (i128::from(outer.x1) - i128::from(outer.x0))
                        .max(i128::from(outer.y1) - i128::from(outer.y0));
                    let big = (outer_span.max(max_diff_span(&options)) + 2 * grid).max(grid);
                    let reason = format!(
                        "{site_desc}: {v} pad orientation and placement within a maximal \
                         rectangle of the site"
                    );
                    constraints.one_of(
                        &format!("site_pad.{}", encoded_key(&[name, v])),
                        Chooses::SiteRect,
                        &options,
                        &reason,
                        &[name.to_string(), v.clone()],
                        big,
                        None,
                    )?;
                }
            } else {
                let mut usable_opts: Vec<usize> = Vec::new();
                let mut all_surviving_rects: Vec<Rect> = Vec::new();
                for (k, orients_k) in by_opt_orients.iter().enumerate() {
                    let mut k_rects: Vec<Rect> = Vec::new();
                    let mut combos: Vec<Vec<Wide>> = Vec::new();
                    for (o, shapes) in orients_k.iter().enumerate() {
                        let fp_grid = round_out_region(
                            pad_box_on_layer(shapes, &terminal.layer).expect("pad on pin layer"),
                            grid,
                        );
                        for (j, r) in rects.iter().enumerate() {
                            if rect_bounds_for_footprint(r, fp_grid, frame_at, row_at, grid)
                                .is_some()
                            {
                                if !k_rects.contains(r) {
                                    k_rects.push(*r);
                                }
                                let mut diffs = if orients_k.len() > 1 {
                                    orient_rows[k][o].clone()
                                } else {
                                    Vec::new()
                                };
                                diffs.extend(orient_end[k][o].iter().cloned());
                                diffs.extend(make_edge_diffs(
                                    v,
                                    fp_vars,
                                    r,
                                    &format!("site orientation {} rectangle {}", o + 1, j + 1),
                                ));
                                combos.push(diffs);
                            }
                        }
                    }
                    if combos.is_empty() {
                        let raw = pad_box_on_layer(&orients_k[0], &terminal.layer)
                            .expect("pad on pin layer");
                        let w_label = site_way_label(way(&choice.options[k]));
                        option_rows.drop(
                            &vec![(choice.name.clone(), k)],
                            &format!(
                                "{site_desc}: {w_label} ({} um x {} um / {} x {} nm) fits no \
                                 maximal rectangle of the nonrectangular site",
                                um(raw.width()),
                                um(raw.height()),
                                raw.width(),
                                raw.height(),
                            ),
                        );
                    } else if !choice.left_out.contains(&way(&choice.options[k]))
                        && !option_rows
                            .dropped
                            .get(choice.name.as_str())
                            .is_some_and(|d| d.contains_key(&k))
                    {
                        usable_opts.push(k);
                        for &r in &k_rects {
                            if !all_surviving_rects.contains(&r) {
                                all_surviving_rects.push(r);
                            }
                        }
                        if let [only] = combos.as_slice() {
                            option_rows
                                .of(&vec![(choice.name.clone(), k)])
                                .extend(only.iter().cloned());
                        } else {
                            total_options += combos.len();
                            if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                                return Err(site_budget_error(
                                    &site_desc,
                                    first_box.width(),
                                    first_box.height(),
                                    rects.len(),
                                    total_options,
                                    "site-containment options",
                                    MAX_SITE_CONTAINMENT_OPTIONS,
                                ));
                            }
                            let outer_k =
                                Rect::bounding(k_rects.iter().copied()).expect("surviving rects");
                            option_rows.of(&vec![(choice.name.clone(), k)]).extend(
                                make_edge_diffs(
                                    v,
                                    fp_vars,
                                    &outer_k,
                                    "site containment outer bounds",
                                ),
                            );
                            option_rows.site_choices.push(GuardedSiteChoice {
                                pick: vec![(choice.name.clone(), k)],
                                guard: None,
                                name: format!("site_pad.{}.{k}", encoded_key(&[name, v])),
                                options: combos,
                                reason: format!(
                                    "{site_desc}: {v} pad orientation and placement within a \
                                     maximal rectangle of the site"
                                ),
                                names: vec![name.to_string(), v.clone()],
                            });
                        }
                    }
                }
                if usable_opts.is_empty() {
                    if let Some(b) = site.region.bounds() {
                        for d in [
                            Wide::new(
                                frame,
                                &format!("{name}.x"),
                                i128::from(b.x0) - frame_at,
                                &format!("{site_desc}: site outer lower x"),
                                &[name],
                            ),
                            Wide::new(
                                &format!("{name}.x"),
                                frame,
                                frame_at - i128::from(b.x1),
                                &format!("{site_desc}: site outer upper x"),
                                &[name],
                            ),
                            Wide::new(
                                row,
                                &format!("{name}.y"),
                                i128::from(b.y0) - row_at,
                                &format!("{site_desc}: site outer lower y"),
                                &[name],
                            ),
                            Wide::new(
                                &format!("{name}.y"),
                                row,
                                row_at - i128::from(b.y1),
                                &format!("{site_desc}: site outer upper y"),
                                &[name],
                            ),
                        ] {
                            add(constraints, &d)?;
                        }
                    }
                } else {
                    let outer = Rect::bounding(all_surviving_rects.iter().copied())
                        .expect("surviving rects");
                    for d in make_edge_diffs(v, fp_vars, &outer, "site containment outer bounds") {
                        add(constraints, &d)?;
                    }
                }
            }
        } else {
            let opt_pads = pad_sets
                .option_pads
                .get(v.as_str())
                .expect("a via's pads by option");
            let layer_pads_by_opt: Vec<Vec<Region>> = opt_pads
                .iter()
                .map(|shapes| {
                    shapes
                        .iter()
                        .filter(|s| s.layer == terminal.layer)
                        .map(|s| Region::of(&s.rect))
                        .collect()
                })
                .collect();
            if layer_pads_by_opt.iter().any(|p| !p.is_empty()) {
                any_dynamic_on_layer = true;
                if layer_pads_by_opt.iter().all(|p| *p == layer_pads_by_opt[0]) {
                    // Identical across all cut options (including single-option draw pass):
                    // treat each pad as a fixed footprint.
                    for &fp in &layer_pads_by_opt[0] {
                        push_fixed(fp);
                    }
                } else {
                    // Pad edges vary across cut options: fix pad edges via `$pad.*`
                    // (`choice_fps`) and constrain those edges to fit one surviving
                    // maximal rectangle so construction and position are chosen jointly.
                    let opt_boxes: Vec<Region> = layer_pads_by_opt
                        .iter()
                        .map(|ps| {
                            let raw = ps
                                .iter()
                                .copied()
                                .reduce(|a, b| Region {
                                    x0: a.x0.min(b.x0),
                                    y0: a.y0.min(b.y0),
                                    x1: a.x1.max(b.x1),
                                    y1: a.y1.max(b.y1),
                                })
                                .expect("pad on pin layer");
                            round_out_region(raw, grid)
                        })
                        .collect();
                    if rects.len() > MAX_SITE_MAXIMAL_RECTS {
                        return Err(site_budget_error(
                            &site_desc,
                            opt_boxes[0].width(),
                            opt_boxes[0].height(),
                            rects.len(),
                            rects.len(),
                            "maximal-rectangle cover",
                            MAX_SITE_MAXIMAL_RECTS,
                        ));
                    }
                    let mut usable_opts: Vec<usize> = Vec::new();
                    for (k, &fp_grid) in opt_boxes.iter().enumerate() {
                        let fits_any = rects.iter().any(|r| {
                            rect_bounds_for_footprint(r, fp_grid, frame_at, row_at, grid).is_some()
                        });
                        if !fits_any {
                            let raw = layer_pads_by_opt[k]
                                .iter()
                                .copied()
                                .reduce(|a, b| Region {
                                    x0: a.x0.min(b.x0),
                                    y0: a.y0.min(b.y0),
                                    x1: a.x1.max(b.x1),
                                    y1: a.y1.max(b.y1),
                                })
                                .expect("pad on pin layer");
                            let w_label = site_way_label(way(&choice.options[k]));
                            option_rows.drop(
                                &vec![(choice.name.clone(), k)],
                                &format!(
                                    "{site_desc}: {w_label} ({} um x {} um / {} x {} nm) fits no \
                                     maximal rectangle of the nonrectangular site",
                                    um(raw.width()),
                                    um(raw.height()),
                                    raw.width(),
                                    raw.height(),
                                ),
                            );
                        } else if !choice.left_out.contains(&way(&choice.options[k]))
                            && !option_rows
                                .dropped
                                .get(choice.name.as_str())
                                .is_some_and(|d| d.contains_key(&k))
                        {
                            usable_opts.push(k);
                        }
                    }
                    if usable_opts.is_empty() {
                        // Every option of this choice was dropped via `option_rows.drop`
                        // above; keep `(name.x, name.y)` anchored to the site's bounds
                        // during discovery before `choose_cuts` reports the refusal.
                        if let Some(b) = site.region.bounds() {
                            for d in [
                                Wide::new(
                                    frame,
                                    &format!("{name}.x"),
                                    i128::from(b.x0) - frame_at,
                                    &format!("{site_desc}: site outer lower x"),
                                    &[name],
                                ),
                                Wide::new(
                                    &format!("{name}.x"),
                                    frame,
                                    frame_at - i128::from(b.x1),
                                    &format!("{site_desc}: site outer upper x"),
                                    &[name],
                                ),
                                Wide::new(
                                    row,
                                    &format!("{name}.y"),
                                    i128::from(b.y0) - row_at,
                                    &format!("{site_desc}: site outer lower y"),
                                    &[name],
                                ),
                                Wide::new(
                                    &format!("{name}.y"),
                                    row,
                                    row_at - i128::from(b.y1),
                                    &format!("{site_desc}: site outer upper y"),
                                    &[name],
                                ),
                            ] {
                                add(constraints, &d)?;
                            }
                        }
                    } else {
                        let surviving_rects: Vec<Rect> = rects
                            .iter()
                            .copied()
                            .filter(|r| {
                                usable_opts.iter().any(|&k| {
                                    rect_bounds_for_footprint(
                                        r,
                                        opt_boxes[k],
                                        frame_at,
                                        row_at,
                                        grid,
                                    )
                                    .is_some()
                                })
                            })
                            .collect();
                        let fp_vars = pad_sets
                            .choice_fps
                            .get(v.as_str())
                            .expect("choice footprints")
                            .iter()
                            .find(|f| f.layer == terminal.layer)
                            .expect("choice footprint on pin layer");
                        if let [only] = surviving_rects.as_slice() {
                            for d in make_edge_diffs(v, fp_vars, only, "site containment") {
                                add(constraints, &d)?;
                            }
                        } else if surviving_rects.len() >= 2 {
                            total_options += surviving_rects.len();
                            if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                                return Err(site_budget_error(
                                    &site_desc,
                                    opt_boxes[usable_opts[0]].width(),
                                    opt_boxes[usable_opts[0]].height(),
                                    rects.len(),
                                    total_options,
                                    "site-containment options",
                                    MAX_SITE_CONTAINMENT_OPTIONS,
                                ));
                            }
                            let outer = Rect::bounding(surviving_rects.iter().copied())
                                .expect("surviving rects");
                            for d in
                                make_edge_diffs(v, fp_vars, &outer, "site containment outer bounds")
                            {
                                add(constraints, &d)?;
                            }
                            let options: Vec<Vec<Wide>> = surviving_rects
                                .iter()
                                .enumerate()
                                .map(|(j, r)| {
                                    make_edge_diffs(
                                        v,
                                        fp_vars,
                                        r,
                                        &format!("site rectangle {}", j + 1),
                                    )
                                })
                                .collect();
                            let span = (i128::from(outer.x1) - i128::from(outer.x0))
                                .max(i128::from(outer.y1) - i128::from(outer.y0));
                            let big = (span + 2 * grid).max(grid);
                            let reason = format!(
                                "{site_desc}: {v} pad within a maximal rectangle of the site"
                            );
                            constraints.one_of(
                                &format!("site_pad.{}", encoded_key(&[name, v])),
                                Chooses::SiteRect,
                                &options,
                                &reason,
                                &[name.to_string(), v.clone()],
                                big,
                                None,
                            )?;
                        }
                    }
                }
            }
        }

        // 3. Optional matched-device cut enclosure footprints (`option_within`)
        //    guarded by the cut-choice option that introduces them.
        let opt_within = pad_sets
            .option_within
            .get(v.as_str())
            .expect("a via's squares");
        if choice.options.len() == 1 {
            if let Some(sq) = opt_within[0] {
                push_fixed(sq);
            }
        } else {
            for (k, maybe_sq) in opt_within.iter().enumerate() {
                let Some(sq) = *maybe_sq else {
                    continue;
                };
                if rects.len() > MAX_SITE_MAXIMAL_RECTS {
                    return Err(site_budget_error(
                        &site_desc,
                        sq.width(),
                        sq.height(),
                        rects.len(),
                        rects.len(),
                        "maximal-rectangle cover",
                        MAX_SITE_MAXIMAL_RECTS,
                    ));
                }
                let surviving: Vec<(i128, i128, i128, i128)> = rects
                    .iter()
                    .filter_map(|r| rect_bounds_for_footprint(r, sq, frame_at, row_at, grid))
                    .collect();
                if surviving.is_empty() {
                    let w_label = site_way_label(way(&choice.options[k]));
                    option_rows.drop(
                        &vec![(choice.name.clone(), k)],
                        &format!(
                            "{site_desc}: matched via {w_label} enclosure ({} um x {} um / \
                             {} x {} nm) fits no maximal rectangle of the nonrectangular site",
                            um(sq.width()),
                            um(sq.height()),
                            sq.width(),
                            sq.height(),
                        ),
                    );
                    continue;
                }
                let make_sq_diffs = |(low_x, high_x, low_y, high_y): (i128, i128, i128, i128),
                                     tag: &str| {
                    vec![
                        Wide::new(
                            frame,
                            &format!("{name}.x"),
                            low_x - frame_at,
                            &format!("{site_desc}: {v} {tag} lower x"),
                            &[name, v.as_str()],
                        ),
                        Wide::new(
                            &format!("{name}.x"),
                            frame,
                            frame_at - high_x,
                            &format!("{site_desc}: {v} {tag} upper x"),
                            &[name, v.as_str()],
                        ),
                        Wide::new(
                            row,
                            &format!("{name}.y"),
                            low_y - row_at,
                            &format!("{site_desc}: {v} {tag} lower y"),
                            &[name, v.as_str()],
                        ),
                        Wide::new(
                            &format!("{name}.y"),
                            row,
                            row_at - high_y,
                            &format!("{site_desc}: {v} {tag} upper y"),
                            &[name, v.as_str()],
                        ),
                    ]
                };
                if let [only] = surviving.as_slice() {
                    option_rows
                        .of(&vec![(choice.name.clone(), k)])
                        .extend(make_sq_diffs(*only, "matched site containment"));
                } else {
                    total_options += surviving.len();
                    if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                        return Err(site_budget_error(
                            &site_desc,
                            sq.width(),
                            sq.height(),
                            rects.len(),
                            total_options,
                            "site-containment options",
                            MAX_SITE_CONTAINMENT_OPTIONS,
                        ));
                    }
                    let min_lx = surviving.iter().map(|b| b.0).min().expect("surviving");
                    let max_hx = surviving.iter().map(|b| b.1).max().expect("surviving");
                    let min_ly = surviving.iter().map(|b| b.2).min().expect("surviving");
                    let max_hy = surviving.iter().map(|b| b.3).max().expect("surviving");
                    option_rows
                        .of(&vec![(choice.name.clone(), k)])
                        .extend(make_sq_diffs(
                            (min_lx, max_hx, min_ly, max_hy),
                            "matched site containment outer bounds",
                        ));
                    let options: Vec<Vec<Wide>> = surviving
                        .iter()
                        .enumerate()
                        .map(|(j, &b)| {
                            make_sq_diffs(b, &format!("matched site rectangle {}", j + 1))
                        })
                        .collect();
                    option_rows.site_choices.push(GuardedSiteChoice {
                        pick: vec![(choice.name.clone(), k)],
                        guard: None,
                        name: format!("site_within.{}.{k}", encoded_key(&[name, v])),
                        options,
                        reason: format!(
                            "{site_desc}: {v} matched enclosure ({} um x {} um) within a maximal \
                             rectangle of the site",
                            um(sq.width()),
                            um(sq.height()),
                        ),
                        names: vec![name.to_string(), v.clone()],
                    });
                }
            }
        }
    }

    if fixed.is_empty() && !any_dynamic_on_layer {
        // Exported pin with no incident segment/via on its layer: still keep
        // the contact point inside the exact nonrectangular site region.
        fixed.push(Region {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        });
    }
    for fp in fixed {
        constrain_fixed_footprint(
            name,
            &terminal.layer,
            &site_desc,
            &rects,
            fp,
            frame,
            frame_at,
            row,
            row_at,
            grid,
            &mut total_options,
            constraints,
        )?;
    }
    Ok(())
}
