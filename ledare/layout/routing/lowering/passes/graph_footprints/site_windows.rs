// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The window of a pin whose terminal is a child's checked site that isn't a
//! rectangle (`SiteWindow`): each footprint that lands on it within one of
//! the site's maximal rectangles, which the solve chooses with the via's cuts
//! and the way that its pads run.

use std::collections::BTreeSet;

use constraints::{Chooses, Constraints};
use geometry::Rect;
use metric::Solver;
use placing::{Footprint, Region, Wide};
use proofs::um;
use reading::{Read, RowsHeld};
use results::{CutChoice, Way, way};
use shapes::Shape;
use via_rows::{GuardedSiteChoice, OptionRows, Pick};

use super::pad_sets::{Pads, Turning};
use super::site_fit::{
    Contact, PointBounds, bounding, encoded_key, max_diff_span, may_take, pad_box_on_layer,
    round_out_region,
};
use super::withins::end_withins_by_way;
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

/// How far `rect` spans, along the axis that it is longer along.
fn longer_span(rect: &Rect) -> i128 {
    (i128::from(rect.x1) - i128::from(rect.x0)).max(i128::from(rect.y1) - i128::from(rect.y0))
}

/// The bounds that hold a point wherever one of `bounds` does.
fn outer_bounds(bounds: &[PointBounds]) -> PointBounds {
    let min_lx = bounds.iter().map(|b| b.0).min().expect("surviving");
    let max_hx = bounds.iter().map(|b| b.1).max().expect("surviving");
    let min_ly = bounds.iter().map(|b| b.2).min().expect("surviving");
    let max_hy = bounds.iter().map(|b| b.3).max().expect("surviving");
    (min_lx, max_hx, min_ly, max_hy)
}

/// A via at the pin whose pads may run either way there (`of`): the rows of
/// its end-aligned withins by option and way (`ends`); its pad on the pin's
/// layer, whose edges are the solve's own (`pad`); and that pad's box in its
/// first option's first way, which the refusals say (`first`).
struct TurningVia<'a> {
    name: &'a str,
    of: Turning<'a>,
    ends: Vec<Vec<Vec<Wide>>>,
    pad: &'a Footprint,
    first: Region,
}

/// How a via's pads may stand in the site: the rows of each way of theirs in
/// each maximal rectangle that holds them so (`options`), and those
/// rectangles, each once (`rects`).
#[derive(Default)]
struct Placements {
    rects: Vec<Rect>,
    options: Vec<Vec<Wide>>,
}

/// Exact nonrectangular site containment for the pin of `contact`, whose
/// checked child site has a nonrectangular canonical region, `rects` its
/// maximal rectangles. Constrains each required rectangular footprint at the
/// pin separately (never collapsing distinct footprints into their bounding
/// box) and lets the solver choose via construction, pad orientation, and
/// landing rectangle jointly without enumerating static pairs.
pub(super) struct SiteWindow<'a> {
    read: &'a Read<'a>,
    held_rows: &'a RowsHeld<'a>,
    pad_sets: &'a Pads,
    dry: bool,
    contact: Contact<'a>,
    rects: Vec<Rect>,
    /// The footprints at this contact that no choice changes (each
    /// constrained separately, never merged into a bounding box; deduplicated
    /// only when identical), in the order met, constrained last.
    fixed: Vec<Region>,
    /// Whether some via whose cuts or whose pads' way the solve chooses lands
    /// on the pin's layer.
    any_dynamic_on_layer: bool,
    /// The options of the choices stated so far at this contact, which
    /// `MAX_SITE_CONTAINMENT_OPTIONS` bounds.
    total_options: usize,
}

impl<'a> SiteWindow<'a> {
    pub(super) fn of(
        read: &'a Read<'a>,
        held_rows: &'a RowsHeld<'a>,
        pad_sets: &'a Pads,
        dry: bool,
        name: &'a str,
        terminal: &'a Shape,
        site: &'a lowered_rows::SiteInfo,
    ) -> SiteWindow<'a> {
        SiteWindow {
            read,
            held_rows,
            pad_sets,
            dry,
            contact: Contact::of(held_rows, name, &terminal.layer, site, read.tech.grid()),
            rects: site.region.maximal_rectangles(),
            fixed: Vec::new(),
            any_dynamic_on_layer: false,
            total_options: 0,
        }
    }

    /// Refused where nothing lands on the pin on its layer and the graph
    /// doesn't export it (`exported`).
    pub(super) fn landed_on(&self, exported: &BTreeSet<String>) -> Result<(), Error> {
        let (name, layer) = (self.contact.pin, self.contact.layer);
        let pads = self.pad_sets.caps.get(name).expect("a node's pads");
        if !exported.contains(name) && !pads.iter().any(|s| s.layer == layer) {
            return Err(Error::Layout(format!(
                "{name}: terminal has no incident segment or via on its layer"
            )));
        }
        Ok(())
    }

    /// `fp` among the fixed footprints.
    pub(super) fn fix(&mut self, fp: Region) {
        if !self.fixed.contains(&fp) {
            self.fixed.push(fp);
        }
    }

    /// The window stated: of each via that lands on the pin, what the solve
    /// chooses of it with where it stands in the site, and then the fixed
    /// footprints. The end-aligned withins that the choices hold join
    /// `handled_withins`.
    pub(super) fn state<S: Solver + Clone>(
        mut self,
        handled_withins: &mut BTreeSet<usize>,
        option_rows: &mut OptionRows,
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        let (pad_sets, name) = (self.pad_sets, self.contact.pin);
        for v in pad_sets.fixed_orient_at.get(name).into_iter().flatten() {
            self.fixed_cuts_via(v, handled_withins, constraints)?;
        }
        for v in pad_sets.choice_at.get(name).into_iter().flatten() {
            self.choice_via(v, handled_withins, option_rows, constraints)?;
        }
        if self.fixed.is_empty() && !self.any_dynamic_on_layer {
            // Exported pin with no incident segment/via on its layer: still keep
            // the contact point inside the exact nonrectangular site region.
            self.fixed.push(Region {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            });
        }
        for fp in std::mem::take(&mut self.fixed) {
            self.fixed_footprint(fp, constraints)?;
        }
        Ok(())
    }

    /// Non-choice via `v` with multiple feasible pad orientations on this site:
    /// select `(orientation, maximal_rect)` jointly via `Constraints::one_of`
    /// so both the single-cut pass and draw replay check cleanly with no
    /// transient auxiliary variables.
    fn fixed_cuts_via<S: Solver + Clone>(
        &mut self,
        v: &'a str,
        handled_withins: &mut BTreeSet<usize>,
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        let turning = self.pad_sets.turning(v).expect("fixed orient pads");
        let Some(via) = self.turning_via(v, turning, handled_withins, constraints)? else {
            return Ok(());
        };
        let placements = self.placements(&via, 0);
        if placements.options.is_empty() {
            return Err(self.fits_nowhere(via.first));
        }
        self.state_placements(&via, &placements, constraints)
    }

    /// Choice via `v` landing at this contact: its pads, whichever way they
    /// run, and the squares of a matched device's cuts.
    fn choice_via<S: Solver + Clone>(
        &mut self,
        v: &'a str,
        handled_withins: &mut BTreeSet<usize>,
        option_rows: &mut OptionRows,
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        let pad_sets = self.pad_sets;
        let (choice, _) = pad_sets.chosen_of.get(v).expect("a via's choice");
        if let Some(turning) = pad_sets.turning(v) {
            let Some(via) = self.turning_via(v, turning, handled_withins, constraints)? else {
                return Ok(());
            };
            if choice.options.len() == 1 {
                let placements = self.placements(&via, 0);
                if placements.options.is_empty() {
                    let raw = self.pad_box(&via.of.ways[0][0]);
                    self.drop_option(choice, 0, raw, option_rows);
                } else {
                    self.state_placements(&via, &placements, constraints)?;
                }
            } else {
                self.state_placements_by_option(&via, choice, option_rows, constraints)?;
            }
        } else {
            self.choice_pads(v, choice, option_rows, constraints)?;
        }
        self.matched_squares(v, choice, option_rows)
    }

    /// Via `name`, whose pads may run either way at the pin (`of`), as
    /// `TurningVia` holds it, the least rows of its end-aligned withins stated
    /// (`end_withins_by_way`). None where it has no pad on the pin's layer.
    fn turning_via<S: Solver + Clone>(
        &mut self,
        name: &'a str,
        of: Turning<'a>,
        handled_withins: &mut BTreeSet<usize>,
        constraints: &mut Constraints<S>,
    ) -> Result<Option<TurningVia<'a>>, Error> {
        let Some(pad) = of.fps.iter().find(|f| f.layer == self.contact.layer) else {
            return Ok(None);
        };
        self.any_dynamic_on_layer = true;
        let first = round_out_region(self.pad_box(&of.ways[0][0]), self.contact.grid);
        self.cover_held(first)?;
        let ends = end_withins_by_way(
            self.read,
            self.held_rows,
            name,
            of.ways,
            self.dry,
            handled_withins,
            constraints,
        )?;
        Ok(Some(TurningVia {
            name,
            of,
            ends,
            pad,
            first,
        }))
    }

    /// How the pads of `via` may stand in the site where the solve takes
    /// option `k` of its cuts.
    fn placements(&self, via: &TurningVia, k: usize) -> Placements {
        let orients = &via.of.ways[k];
        let mut found = Placements::default();
        for (o, shapes) in orients.iter().enumerate() {
            let fp_grid = round_out_region(self.pad_box(shapes), self.contact.grid);
            for (j, r) in self.rects.iter().enumerate() {
                if self.contact.fits(r, fp_grid).is_none() {
                    continue;
                }
                if !found.rects.contains(r) {
                    found.rects.push(*r);
                }
                // The edges of an option whose pads run one way alone are its
                // cuts' rows' (`via_pads::chosen_held`).
                let mut diffs = if orients.len() > 1 {
                    via.of.rows[k][o].clone()
                } else {
                    Vec::new()
                };
                diffs.extend(via.ends[k][o].iter().cloned());
                diffs.extend(self.contact.pad_within(
                    via.name,
                    via.pad,
                    r,
                    &format!("site orientation {} rectangle {}", o + 1, j + 1),
                ));
                found.options.push(diffs);
            }
        }
        found
    }

    /// One of `placements`, one or more, of `via`'s pads stated, as the solve
    /// chooses it where there are several.
    fn state_placements<S: Solver + Clone>(
        &mut self,
        via: &TurningVia,
        placements: &Placements,
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        let options = &placements.options;
        if let [only] = options.as_slice() {
            for d in only {
                add(constraints, d)?;
            }
            return Ok(());
        }
        self.options_held(options.len(), via.first)?;
        let outer = self.state_outer(via.name, via.pad, &placements.rects, constraints)?;
        let span = longer_span(&outer).max(max_diff_span(options));
        let reason = self.placement_reason(via.name);
        self.state_one_of(via.name, options, &reason, span, constraints)
    }

    /// One of the placements of `via`'s pads held where the solve takes each
    /// option of `choice`, its cuts', an option that has none dropped, and the
    /// pad's edges within what the options' rectangles span in every pass.
    fn state_placements_by_option<S: Solver + Clone>(
        &mut self,
        via: &TurningVia,
        choice: &CutChoice,
        option_rows: &mut OptionRows,
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        let v = via.name;
        let mut all_surviving_rects: Vec<Rect> = Vec::new();
        for (k, orients) in via.of.ways.iter().enumerate() {
            let Placements { rects, options } = self.placements(via, k);
            if options.is_empty() {
                let raw = self.pad_box(&orients[0]);
                self.drop_option(choice, k, raw, option_rows);
                continue;
            }
            if !may_take(choice, k, option_rows) {
                continue;
            }
            for &r in &rects {
                if !all_surviving_rects.contains(&r) {
                    all_surviving_rects.push(r);
                }
            }
            let pick: Pick = vec![(choice.name.clone(), k)];
            if let [only] = options.as_slice() {
                option_rows.of(&pick).extend(only.iter().cloned());
                continue;
            }
            self.options_held(options.len(), via.first)?;
            let outer = Rect::bounding(rects).expect("surviving rects");
            option_rows.of(&pick).extend(self.contact.pad_within(
                v,
                via.pad,
                &outer,
                "site containment outer bounds",
            ));
            option_rows.site_choices.push(GuardedSiteChoice {
                pick,
                guard: None,
                name: format!("site_pad.{}.{k}", encoded_key(&[self.contact.pin, v])),
                options,
                reason: self.placement_reason(v),
                names: vec![self.contact.pin.to_string(), v.to_string()],
            });
        }
        // Each option that the solve may take gives a rectangle at least.
        if all_surviving_rects.is_empty() {
            return self.state_site_bounds(constraints);
        }
        self.state_outer(v, via.pad, &all_surviving_rects, constraints)?;
        Ok(())
    }

    /// The pads on the pin's layer of via `v`, of `choice`, each option's
    /// running one way alone, within the site.
    fn choice_pads<S: Solver + Clone>(
        &mut self,
        v: &str,
        choice: &CutChoice,
        option_rows: &mut OptionRows,
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        let opt_pads = self
            .pad_sets
            .option_pads
            .get(v)
            .expect("a via's pads by option");
        let layer_pads_by_opt: Vec<Vec<Region>> = opt_pads
            .iter()
            .map(|shapes| {
                shapes
                    .iter()
                    .filter(|s| s.layer == self.contact.layer)
                    .map(|s| Region::of(&s.rect))
                    .collect()
            })
            .collect();
        if layer_pads_by_opt.iter().all(Vec::is_empty) {
            return Ok(());
        }
        self.any_dynamic_on_layer = true;
        if layer_pads_by_opt.iter().all(|p| *p == layer_pads_by_opt[0]) {
            // Identical across all cut options (including single-option draw pass):
            // treat each pad as a fixed footprint.
            for &fp in &layer_pads_by_opt[0] {
                self.fix(fp);
            }
            return Ok(());
        }
        // Pad edges vary across cut options: fix pad edges via `$pad.*`
        // (`choice_fps`) and constrain those edges to fit one surviving
        // maximal rectangle so construction and position are chosen jointly.
        let raw_boxes: Vec<Region> = layer_pads_by_opt
            .into_iter()
            .map(|pads| bounding(pads).expect("pad on pin layer"))
            .collect();
        let opt_boxes: Vec<Region> = raw_boxes
            .iter()
            .map(|&raw| round_out_region(raw, self.contact.grid))
            .collect();
        self.cover_held(opt_boxes[0])?;
        let mut usable_boxes: Vec<Region> = Vec::new();
        for (k, &fp_grid) in opt_boxes.iter().enumerate() {
            if !self.fits_somewhere(fp_grid) {
                self.drop_option(choice, k, raw_boxes[k], option_rows);
            } else if may_take(choice, k, option_rows) {
                usable_boxes.push(fp_grid);
            }
        }
        if usable_boxes.is_empty() {
            return self.state_site_bounds(constraints);
        }
        self.varying_pad(v, &usable_boxes, constraints)
    }

    /// The pad of via `v` on the pin's layer, whose edges are the solve's own
    /// and whose options that the solve may take draw it as `boxes`, held
    /// within one of the maximal rectangles that hold one of them.
    fn varying_pad<S: Solver + Clone>(
        &mut self,
        v: &str,
        boxes: &[Region],
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        let surviving_rects: Vec<Rect> = self
            .rects
            .iter()
            .copied()
            .filter(|r| boxes.iter().any(|&fp| self.contact.fits(r, fp).is_some()))
            .collect();
        let pad = self
            .pad_sets
            .choice_fps
            .get(v)
            .expect("choice footprints")
            .iter()
            .find(|f| f.layer == self.contact.layer)
            .expect("choice footprint on pin layer");
        if let [only] = surviving_rects.as_slice() {
            for d in self.contact.pad_within(v, pad, only, "site containment") {
                add(constraints, &d)?;
            }
            return Ok(());
        }
        self.options_held(surviving_rects.len(), boxes[0])?;
        let outer = self.state_outer(v, pad, &surviving_rects, constraints)?;
        let options: Vec<Vec<Wide>> = surviving_rects
            .iter()
            .enumerate()
            .map(|(j, r)| {
                self.contact
                    .pad_within(v, pad, r, &format!("site rectangle {}", j + 1))
            })
            .collect();
        let reason = format!(
            "{}: {v} pad within a maximal rectangle of the site",
            self.contact.desc
        );
        self.state_one_of(v, &options, &reason, longer_span(&outer), constraints)
    }

    /// Optional matched-device cut enclosure footprints (`option_within`) of
    /// via `v`, guarded by the option of `choice`, its cuts', that introduces
    /// them.
    fn matched_squares(
        &mut self,
        v: &str,
        choice: &CutChoice,
        option_rows: &mut OptionRows,
    ) -> Result<(), Error> {
        let opt_within = self.pad_sets.option_within.get(v).expect("a via's squares");
        if choice.options.len() == 1 {
            if let Some(sq) = opt_within[0] {
                self.fix(sq);
            }
            return Ok(());
        }
        let name = self.contact.pin;
        for (k, maybe_sq) in opt_within.iter().enumerate() {
            let Some(sq) = *maybe_sq else {
                continue;
            };
            self.cover_held(sq)?;
            let surviving = self.surviving(sq);
            if surviving.is_empty() {
                let what = format!("matched via {} enclosure", option_label(choice, k));
                option_rows.drop(
                    &vec![(choice.name.clone(), k)],
                    &self.fits_no_rectangle(&what, sq),
                );
                continue;
            }
            let square_within = |bounds: PointBounds, what: &str| {
                self.contact
                    .point_within(name, bounds, &format!("{v} {what}"), &[name, v])
            };
            let pick: Pick = vec![(choice.name.clone(), k)];
            if let [only] = surviving.as_slice() {
                option_rows
                    .of(&pick)
                    .extend(square_within(*only, "matched site containment"));
                continue;
            }
            let options: Vec<Vec<Wide>> = surviving
                .iter()
                .enumerate()
                .map(|(j, &b)| square_within(b, &format!("matched site rectangle {}", j + 1)))
                .collect();
            let outer = square_within(
                outer_bounds(&surviving),
                "matched site containment outer bounds",
            );
            self.options_held(surviving.len(), sq)?;
            option_rows.of(&pick).extend(outer);
            option_rows.site_choices.push(GuardedSiteChoice {
                pick,
                guard: None,
                name: format!("site_within.{}.{k}", encoded_key(&[name, v])),
                options,
                reason: format!(
                    "{}: {v} matched enclosure ({} um x {} um) within a maximal rectangle of the \
                     site",
                    self.contact.desc,
                    um(sq.width()),
                    um(sq.height()),
                ),
                names: vec![name.to_string(), v.to_string()],
            });
        }
        Ok(())
    }

    /// Constrains a single fixed footprint `fp` at the pin to lie inside at
    /// least one maximal rectangle of the site. Emits 4 plain differences
    /// when exactly one rectangle survives, or tight outer bounding differences
    /// plus a `Constraints::one_of` (`Chooses::SiteRect`) choice when 2 or more
    /// survive.
    fn fixed_footprint<S: Solver + Clone>(
        &mut self,
        fp: Region,
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        self.cover_held(fp)?;
        let surviving = self.surviving(fp);
        if surviving.is_empty() {
            return Err(self.fits_nowhere(fp));
        }
        let (name, grid) = (self.contact.pin, self.contact.grid);
        if let [only] = surviving.as_slice() {
            for d in self
                .contact
                .point_within(name, *only, "site containment", &[name])
            {
                add(constraints, &d)?;
            }
            return Ok(());
        }
        self.options_held(surviving.len(), fp)?;
        let outer = outer_bounds(&surviving);
        for d in self
            .contact
            .point_within(name, outer, "site containment outer bounds", &[name])
        {
            add(constraints, &d)?;
        }
        let options: Vec<Vec<Wide>> = surviving
            .iter()
            .enumerate()
            .map(|(j, &b)| {
                self.contact
                    .point_within(name, b, &format!("site rectangle {}", j + 1), &[name])
            })
            .collect();
        let (min_lx, max_hx, min_ly, max_hy) = outer;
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
            "{}: {} um x {} um footprint within a maximal rectangle of the site",
            self.contact.desc,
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

    /// The box of the pads among `shapes` on the pin's layer, a via's that has
    /// one there.
    fn pad_box(&self, shapes: &[Shape]) -> Region {
        pad_box_on_layer(shapes, self.contact.layer).expect("pad on pin layer")
    }

    /// Where the pin's point may stand in each maximal rectangle that holds
    /// `fp` about it, in their order.
    fn surviving(&self, fp: Region) -> Vec<PointBounds> {
        self.rects
            .iter()
            .filter_map(|r| self.contact.fits(r, fp))
            .collect()
    }

    /// Whether a maximal rectangle of the site holds `fp` about the pin's
    /// point.
    fn fits_somewhere(&self, fp: Region) -> bool {
        self.rects
            .iter()
            .any(|r| self.contact.fits(r, fp).is_some())
    }

    /// Refused, for footprint `fp`, where the site has more than
    /// `MAX_SITE_MAXIMAL_RECTS` maximal rectangles.
    fn cover_held(&self, fp: Region) -> Result<(), Error> {
        if self.rects.len() > MAX_SITE_MAXIMAL_RECTS {
            return Err(site_budget_error(
                &self.contact.desc,
                fp.width(),
                fp.height(),
                self.rects.len(),
                self.rects.len(),
                "maximal-rectangle cover",
                MAX_SITE_MAXIMAL_RECTS,
            ));
        }
        Ok(())
    }

    /// A choice of `more` options, for footprint `fp`, counted among the
    /// contact's, refused where they then pass `MAX_SITE_CONTAINMENT_OPTIONS`.
    fn options_held(&mut self, more: usize, fp: Region) -> Result<(), Error> {
        self.total_options += more;
        if self.total_options > MAX_SITE_CONTAINMENT_OPTIONS {
            return Err(site_budget_error(
                &self.contact.desc,
                fp.width(),
                fp.height(),
                self.rects.len(),
                self.total_options,
                "site-containment options",
                MAX_SITE_CONTAINMENT_OPTIONS,
            ));
        }
        Ok(())
    }

    /// The refusal of a footprint `fp` that no maximal rectangle holds.
    fn fits_nowhere(&self, fp: Region) -> Error {
        Error::Layout(format!(
            "{}: required {} um x {} um ({} x {} nm) footprint on {} fits no maximal rectangle of \
             the nonrectangular site ({} maximal rectangles)",
            self.contact.desc,
            um(fp.width()),
            um(fp.height()),
            fp.width(),
            fp.height(),
            self.contact.layer,
            self.rects.len(),
        ))
    }

    /// Why an option is dropped whose footprint `fp`, `what`, no maximal
    /// rectangle holds.
    fn fits_no_rectangle(&self, what: &str, fp: Region) -> String {
        format!(
            "{}: {what} ({} um x {} um / {} x {} nm) fits no maximal rectangle of the \
             nonrectangular site",
            self.contact.desc,
            um(fp.width()),
            um(fp.height()),
            fp.width(),
            fp.height(),
        )
    }

    /// Option `k` of `choice` dropped, whose pad on the pin's layer, `raw`, no
    /// maximal rectangle holds.
    fn drop_option(&self, choice: &CutChoice, k: usize, raw: Region, option_rows: &mut OptionRows) {
        option_rows.drop(
            &vec![(choice.name.clone(), k)],
            &self.fits_no_rectangle(option_label(choice, k), raw),
        );
    }

    /// Every option of a via's choice was dropped via `option_rows.drop`;
    /// keep the pin's point anchored to the site's bounds during discovery
    /// before `choose_cuts` reports the refusal.
    fn state_site_bounds<S: Solver + Clone>(
        &self,
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        if let Some(b) = self.contact.site.region.bounds() {
            let bounds = (b.x0.into(), b.x1.into(), b.y0.into(), b.y1.into());
            let name = self.contact.pin;
            for d in self
                .contact
                .point_within(name, bounds, "site outer", &[name])
            {
                add(constraints, &d)?;
            }
        }
        Ok(())
    }

    /// The edges of via `v`'s pad `pad` stated within what `rects`, one or
    /// more, span, which is given.
    fn state_outer<S: Solver + Clone>(
        &self,
        v: &str,
        pad: &Footprint,
        rects: &[Rect],
        constraints: &mut Constraints<S>,
    ) -> Result<Rect, Error> {
        let outer = Rect::bounding(rects.iter().copied()).expect("surviving rects");
        for d in self
            .contact
            .pad_within(v, pad, &outer, "site containment outer bounds")
        {
            add(constraints, &d)?;
        }
        Ok(outer)
    }

    /// One of `options` of via `v`'s pad within the site stated, as the solve
    /// chooses it; `span` how far apart two of them may hold it.
    fn state_one_of<S: Solver + Clone>(
        &self,
        v: &str,
        options: &[Vec<Wide>],
        reason: &str,
        span: i128,
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        let (name, grid) = (self.contact.pin, self.contact.grid);
        constraints.one_of(
            &format!("site_pad.{}", encoded_key(&[name, v])),
            Chooses::SiteRect,
            options,
            reason,
            &[name.to_string(), v.to_string()],
            (span + 2 * grid).max(grid),
            None,
        )?;
        Ok(())
    }

    fn placement_reason(&self, v: &str) -> String {
        format!(
            "{}: {v} pad orientation and placement within a maximal rectangle of the site",
            self.contact.desc
        )
    }
}

/// How option `k` of `choice` draws its cuts, as a dropped option's reason
/// says it.
fn option_label(choice: &CutChoice, k: usize) -> &'static str {
    site_way_label(way(&choice.options[k]))
}
