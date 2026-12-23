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
use results::CutChoice;
use shapes::Shape;
use via_rows::{GuardedSiteChoice, OptionRows, Pick};

use super::pad_sets::Pads;
use super::site_fit::{
    Contact, encoded_key, max_diff_span, may_take, pad_box_on_layer, round_out_region,
};
use super::withins::AccessOrientEndWithins;
use super::{Error, add};

/// An `access()` landing via at a checked child site: `access` by its pin's
/// `contact` there, on `side`, up or down, of the site, whose region spans
/// `bounds`; and what a choice of where it stands is called in a conflict,
/// `reason` and `names`, with the least of its big coefficient (`base_big`).
struct AccessLanding<'a> {
    access: &'a graph_rust_proto::ledare::routing::NativeAccess,
    contact: Contact<'a>,
    side: AccessSide,
    bounds: Rect,
    reason: String,
    names: Vec<String>,
    base_big: i128,
}

impl<'a> AccessLanding<'a> {
    /// `access`'s landing, None where its pin stands at no checked site, or
    /// where it escapes neither up nor down.
    fn of(
        read: &'a Read,
        held_rows: &'a RowsHeld,
        access: &'a graph_rust_proto::ledare::routing::NativeAccess,
        base_big: i128,
    ) -> Option<AccessLanding<'a>> {
        let site = read.pin_sites.get(access.pin.as_str())?;
        let terminal = read.terminals.get(access.pin.as_str())?;
        let side = match access.side.as_known()? {
            side @ (AccessSide::UP | AccessSide::DOWN) => side,
            _ => return None,
        };
        let bounds = site.region.bounds()?;
        let contact = Contact::of(
            held_rows,
            &access.pin,
            &terminal.layer,
            site,
            read.tech.grid(),
        );
        let v = &access.landing;
        let reason = format!(
            "{}: {v} access landing wholly inside the pin or strictly clear on escape",
            contact.desc
        );
        Some(AccessLanding {
            access,
            contact,
            side,
            bounds,
            reason,
            names: vec![access.name.clone(), access.pin.clone(), v.clone()],
            base_big,
        })
    }

    /// Whether the differences stated so far hold the landing's pad `vp`
    /// strictly clear of the whole site on its side.
    fn is_already_clear<S: Solver + Clone>(
        &self,
        constraints: &mut Constraints<S>,
        vp: Rect,
    ) -> Result<bool, Error> {
        let Contact { row, row_at, .. } = self.contact;
        let vy = format!("{}.y", self.access.landing);
        match self.side {
            AccessSide::DOWN => Ok(constraints.holds(
                &vy,
                row,
                row_at - (i128::from(self.bounds.y0) - i128::from(vp.y1)),
            )?),
            AccessSide::UP => Ok(constraints.holds(
                row,
                &vy,
                (i128::from(self.bounds.y1) - i128::from(vp.y0)) - row_at,
            )?),
            _ => Ok(false),
        }
    }

    /// Builds disjunctive containment-or-clearance options keeping the landing
    /// via's pad `vp` on the pin's layer either wholly inside one maximal
    /// rectangle of the checked child site or strictly clear of the site on
    /// `side` (zero interior overlap), so the via never partially overhangs a
    /// checked child site boundary.
    fn options(&self, vp: Rect) -> Vec<Vec<Wide>> {
        let mut options = self.options_inside(vp);
        options.extend(self.options_clear(vp));
        options
    }

    /// Landing pad wholly inside one maximal rectangle of the site.
    fn options_inside(&self, vp: Rect) -> Vec<Vec<Wide>> {
        let landing = &self.access.landing;
        let names: Vec<&str> = self.names.iter().map(String::as_str).collect();
        let rects = self.contact.site.region.maximal_rectangles();
        rects
            .iter()
            .enumerate()
            .filter_map(|(j, r)| {
                let bounds = self.contact.fits(r, Region::of(&vp))?;
                let what = format!("{landing} landing inside pin rectangle {}", j + 1);
                Some(self.contact.point_within(landing, bounds, &what, &names))
            })
            .collect()
    }

    /// Landing pad escaped strictly clear of `site.region` on `side`:
    /// compute the exact maximal empty rectangles of `R^2 \ site.region`
    /// using a 1 nm sentinel box around `bounds` (edges touching the sentinel
    /// remain unbounded). This uniformly covers escaping strictly clear of
    /// the entire site, stepped corners, C-shape cavities, and ring holes.
    fn options_clear(&self, vp: Rect) -> Vec<Vec<Wide>> {
        let Contact {
            site,
            frame,
            frame_at,
            row,
            row_at,
            grid,
            ..
        } = self.contact;
        let (bounds, landing) = (self.bounds, &self.access.landing);
        let (vx, vy) = (format!("{landing}.x"), format!("{landing}.y"));
        let names: Vec<&str> = self.names.iter().map(String::as_str).collect();
        let fp = Region::of(&vp);
        let ceil_div = |n: i128| -floor_div_wide(-n, grid);
        let outer = Rect::new(
            bounds.x0.saturating_sub(1),
            bounds.y0.saturating_sub(1),
            bounds.x1.saturating_add(1),
            bounds.y1.saturating_add(1),
        );
        let mut options: Vec<Vec<Wide>> = Vec::new();
        for r in site.region.complement_in(&outer).maximal_rectangles() {
            let lo_x = (r.x0 > outer.x0).then_some(r.x0);
            let hi_x = (r.x1 < outer.x1).then_some(r.x1);
            let lo_y = (r.y0 > outer.y0).then_some(r.y0);
            let hi_y = (r.y1 < outer.y1).then_some(r.y1);
            let matches_side = match self.side {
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
            // The distances that hold the pad within each bounded edge of the
            // rectangle, passed over where they leave it no place on the grid.
            let low_x = lo_x.map(|x| i128::from(x) - fp.x0 - frame_at);
            let high_x = hi_x.map(|x| frame_at - (i128::from(x) - fp.x1));
            let low_y = lo_y.map(|y| i128::from(y) - fp.y0 - row_at);
            let high_y = hi_y.map(|y| row_at - (i128::from(y) - fp.y1));
            let empty = |low: Option<i128>, high: Option<i128>| {
                low.zip(high)
                    .is_some_and(|(low, high)| ceil_div(low) + ceil_div(high) > 0)
            };
            if empty(low_x, high_x) || empty(low_y, high_y) {
                continue;
            }
            let clear = |before: &str, after: &str, distance: i128, way: &str| {
                let reason = format!("{}: {landing} landing clear {way}", self.contact.desc);
                Wide::new(before, after, distance, &reason, &names)
            };
            let mut edges = Vec::new();
            if let Some(low) = low_x {
                edges.push(clear(frame, &vx, low, "lower x"));
            }
            if let Some(high) = high_x {
                edges.push(clear(&vx, frame, high, "upper x"));
            }
            if let Some((ly0, low)) = lo_y.zip(low_y) {
                edges.push(clear(row, &vy, low, &format!("above {ly0}")));
            }
            if let Some((hy1, high)) = hi_y.zip(high_y) {
                edges.push(clear(&vy, row, high, &format!("below {hy1}")));
            }
            options.push(edges);
        }
        options
    }

    /// The options of the landing where the solve takes option `k` of its cuts,
    /// 0 where it chooses none of them: of its pads by each way that they may
    /// run, `access_end_withins` the rows of its end-aligned withins there, or
    /// of its pads that run one way.
    fn options_of<S: Solver + Clone>(
        &self,
        pad_sets: &Pads,
        k: usize,
        access_end_withins: &AccessOrientEndWithins,
        constraints: &mut Constraints<S>,
    ) -> Result<Vec<Vec<Wide>>, Error> {
        let v = self.access.landing.as_str();
        if let Some(turning) = pad_sets.turning(v) {
            let end_rows = access_end_withins.get(v).map(|e| e[k].as_slice());
            return self.options_by_way(constraints, &turning.ways[k], &turning.rows[k], end_rows);
        }
        let pads = match pad_sets.option_pads.get(v) {
            Some(by_option) => Some(&by_option[k]),
            None => pad_sets.own.get(v),
        };
        let Some(pads) = pads else {
            return Ok(Vec::new());
        };
        self.options_by_way(constraints, std::slice::from_ref(pads), &[], None)
    }

    /// The options of `orients`, the landing's pads by the way that they run:
    /// each way's (`options`) with the rows that put its pad's edges there,
    /// `orient_rows`, where there are several ways, and those of its
    /// end-aligned withins, `end_rows`. None of a way without a pad on the
    /// pin's layer, nor of one that is clear of the site already and has no
    /// such rows; one that has them is pinned to its way even so.
    fn options_by_way<S: Solver + Clone>(
        &self,
        constraints: &mut Constraints<S>,
        orients: &[Vec<Shape>],
        orient_rows: &[Vec<Wide>],
        end_rows: Option<&[Vec<Wide>]>,
    ) -> Result<Vec<Vec<Wide>>, Error> {
        let mut all_combos: Vec<Vec<Wide>> = Vec::new();
        for (o, shapes) in orients.iter().enumerate() {
            let Some(vp) = pad_box_on_layer(shapes, self.contact.layer).and_then(|r| r.rect())
            else {
                continue;
            };
            let mut held: Vec<Wide> = Vec::new();
            if orients.len() > 1 {
                held.extend(orient_rows[o].iter().cloned());
            }
            if let Some(end) = end_rows {
                held.extend(end[o].iter().cloned());
            }
            if !self.is_already_clear(constraints, vp)? {
                for land in self.options(vp) {
                    all_combos.push(held.iter().cloned().chain(land).collect());
                }
            } else if !held.is_empty() {
                all_combos.push(held);
            }
        }
        Ok(all_combos)
    }

    /// One of `options` stated, if there are any, as the solve chooses it
    /// where there are several.
    fn state<S: Solver + Clone>(
        &self,
        options: &[Vec<Wide>],
        constraints: &mut Constraints<S>,
    ) -> Result<(), Error> {
        if let [only] = options {
            for d in only {
                add(constraints, d)?;
            }
        } else if !options.is_empty() {
            let grid = self.contact.grid;
            let big = self
                .base_big
                .max(max_diff_span(options) + 2 * grid)
                .max(grid);
            constraints.one_of(
                &self.choice_name(),
                Chooses::SiteRect,
                options,
                &self.reason,
                &self.names,
                big,
                None,
            )?;
        }
        Ok(())
    }

    /// One of `options` held, if there are any, where the solve takes option
    /// `k` of `choice`, the landing's cuts'.
    fn state_of_option(
        &self,
        choice: &CutChoice,
        k: usize,
        options: Vec<Vec<Wide>>,
        option_rows: &mut OptionRows,
    ) {
        let pick: Pick = vec![(choice.name.clone(), k)];
        if let [only] = options.as_slice() {
            option_rows.of(&pick).extend(only.iter().cloned());
        } else if !options.is_empty() {
            option_rows.site_choices.push(GuardedSiteChoice {
                pick,
                guard: None,
                name: format!("{}.{k}", self.choice_name()),
                options,
                reason: self.reason.clone(),
                names: self.names.clone(),
            });
        }
    }

    fn choice_name(&self) -> String {
        let key = encoded_key(&[&self.access.name, &self.access.landing]);
        format!("access_site.{key}")
    }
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
    let base_big = placing::big(&read.base_shapes);
    for access in &read.graph.accesses {
        let Some(landing) = AccessLanding::of(read, held_rows, access, base_big) else {
            continue;
        };
        let choice = pad_sets
            .chosen_of
            .get(access.landing.as_str())
            .map(|(choice, _)| choice)
            .filter(|choice| choice.options.len() > 1);
        let Some(choice) = choice else {
            let options = landing.options_of(pad_sets, 0, access_end_withins, constraints)?;
            landing.state(&options, constraints)?;
            continue;
        };
        for k in 0..choice.options.len() {
            if may_take(choice, k, option_rows) {
                let options = landing.options_of(pad_sets, k, access_end_withins, constraints)?;
                landing.state_of_option(choice, k, options, option_rows);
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
    // matching `SiteWindow`'s grid-rounded `$pad.*` boxes so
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
