// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Applying site binaries, per-alternative local rows (with LP-visible bounds
//! on private variables and objective deltas), and guarded keep-off.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use constraints::{Constraints, row};
use graph_footprints::Assembled;
use keep_off::{
    Before, Guarded, GuardedFootprint, GuardedKeptOff, Moves, classifying, kept_off_guarded,
};
use metric::Solver;
use placing::Footprint;
use reading::Read;
use request::BoundLine;
use shapes::Shape;

use super::Context;
use super::guards::{fault, guarded_edge};
use crate::Error;
use crate::site_locals::{DeadKind, Given, Local, Uncond};
use crate::site_symmetry::{one_of_each, orbits_bound};

/// More than any coordinate of a lowering's solve, in grid steps, rounded up
/// (`reach_of`): `placing::big`, more than any distance between two of its
/// coordinates, past the farthest edge from the origin of the shapes,
/// terminals, placed objects and row/frame envelopes that it draws on, plus
/// any explicit row/frame gap or latch-up margins (`placed.reach_margin()`),
/// delegated to [`request::bound_lines_reach_units`] so bound-line displacement
/// uses the exact same conservative calculation as [`crate::solve_big`].
pub(super) fn reach_of(
    shapes: &[Shape],
    bound_lines: &[BoundLine],
    placed: Option<&lowered_rows::Rows>,
    correspondences: usize,
    grid: i64,
) -> Option<i128> {
    let farthest = shapes
        .iter()
        .flat_map(|s| [s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1])
        .map(|edge| i128::from(edge).abs())
        .max()
        .unwrap_or(0);
    request::bound_lines_reach_units(
        placing::big(shapes),
        farthest,
        bound_lines,
        placed,
        correspondences,
        grid,
    )
}

pub(super) fn compute_reach(
    given: &Given<'_>,
    read: &Read<'_>,
    placed: Option<&lowered_rows::Rows>,
    grid: i64,
) -> Option<i128> {
    let mut shapes: Vec<Shape> = read.base_shapes.clone();
    shapes.extend(read.terminals.iter().map(|(_, s)| s.clone()));
    shapes.extend(read.objects.iter().map(|(_, o)| Shape::new("", o.rect, "")));
    if let Some(placed) = placed {
        for r in &placed.rows {
            shapes.push(Shape::new("", r.envelope, ""));
        }
        for f in &placed.frames {
            shapes.push(Shape::new("", f.envelope, ""));
            shapes.push(Shape::new("", f.extent, ""));
        }
    }
    reach_of(
        &shapes,
        &given.request.placed.bound_lines,
        placed,
        given.sites.graph.correspondences.len(),
        grid,
    )
}

/// Short-circuit with a structural refusal only when EVERY alternative of an
/// orbit is structurally excluded; if any alternative was excluded by geometry
/// (e.g. pinned rows), let the solver emit a `Constraint` failure carrying the
/// dead-alternative rows.
pub(super) fn check_structural_orbit_refusals<S: Solver + Clone>(
    given: &Given<'_>,
    locals: &[Local<S>],
) -> Result<(), Error> {
    for (o, orbit) in given.sites.orbits.iter().enumerate() {
        let orbit_locals: Vec<&Local<S>> = locals.iter().filter(|l| l.orbit == o).collect();
        let all_structural = orbit_locals.iter().all(|l| {
            l.dead
                .as_ref()
                .is_some_and(|d| d.kind == DeadKind::Structural)
        });
        if all_structural {
            let first = &given.sites.graph.sites[orbit.sites[0]];
            let why: Vec<String> = orbit_locals
                .iter()
                .map(|l| {
                    format!(
                        "{}: {}",
                        l.choice[0].1,
                        l.dead.as_ref().map_or("", |d| d.why.as_str())
                    )
                })
                .collect();
            return Err(Error::Layout(format!(
                "site {}: none of its alternatives can be drawn: {}",
                first.name,
                why.join("; ")
            )));
        }
    }
    Ok(())
}

/// Install the site one-hot/orbit binaries, dead-alternative refusal rows, and
/// each live alternative's local rows.
pub(super) fn apply_site_binaries_and_locals<S: Solver + Clone>(
    given: &Given<'_>,
    constraints: &mut Constraints<S>,
    frozen: &mut Constraints<S>,
    uncond: &Uncond,
    locals: &mut [Local<S>],
    private: &[BTreeSet<String>],
    reach: Option<i128>,
) -> Result<(), Error> {
    one_of_each(constraints, given.sites)?;
    orbits_bound(constraints, given.sites)?;
    for (n, l) in locals.iter_mut().enumerate() {
        match &l.dead {
            Some(dead) => constraints.add_row(row(
                vec![(l.guard.clone(), 1)],
                0,
                Some(0),
                &format!(
                    "site {}'s alternative {}: {}",
                    l.choice[0].0, l.choice[0].1, dead.why
                ),
                &[l.choice[0].0.clone()],
                "",
                if dead.kind == DeadKind::Geometry {
                    conflicts::SITE_GEOMETRY
                } else {
                    ""
                },
            )?),
            None => local_rows(constraints, frozen, uncond, l, &private[n], n, reach)?,
        }
    }
    Ok(())
}

/// Cached probe lookup returning `[lo, hi]` bounds in grid units for any
/// variable of a local alternative.
struct GridBounds<'a, S: Solver + Clone> {
    probe: Option<&'a mut Constraints<S>>,
    pinned: BTreeMap<String, i64>,
    grid: i128,
    cache: HashMap<String, (Option<i128>, Option<i128>)>,
}

impl<'a, S: Solver + Clone> GridBounds<'a, S> {
    fn new(
        probe: Option<&'a mut Constraints<S>>,
        pinned: BTreeMap<String, i64>,
        grid: i128,
    ) -> Self {
        Self {
            probe,
            pinned,
            grid,
            cache: HashMap::new(),
        }
    }

    fn of(&mut self, v: &str) -> Result<(Option<i128>, Option<i128>), Error> {
        if v == "$zero" {
            return Ok((Some(0), Some(0)));
        }
        if let Some(&at) = self.pinned.get(v) {
            let u = exact::floor_div_wide(i128::from(at), self.grid);
            return Ok((Some(u), Some(u)));
        }
        if let Some(&found) = self.cache.get(v) {
            return Ok(found);
        }
        let found = match self.probe.as_mut() {
            Some(p) => {
                let (lo, hi) = p.between("$zero", v)?;
                (
                    lo.map(|nm| -exact::floor_div_wide(-nm, self.grid)),
                    hi.map(|nm| exact::floor_div_wide(nm, self.grid)),
                )
            }
            None => (None, None),
        };
        self.cache.insert(v.to_string(), found);
        Ok(found)
    }
}

/// Emit unconditional LP-visible bounds `lo * g <= v <= hi * g` (or equality
/// `v == lo * g` when `lo == hi`) when `|lo|, |hi|` stay inside CP-SAT's
/// row-activity ceiling.
#[allow(clippy::too_many_arguments)]
fn try_add_lp_bounds<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    var: &str,
    g: &str,
    lo: i128,
    hi: i128,
    eq_reason: &str,
    lo_reason: &str,
    hi_reason: &str,
    names: &[String],
) -> bool {
    const MAX_LP_BOUND: i128 = 1i128 << 60;
    if lo.abs() > MAX_LP_BOUND || hi.abs() > MAX_LP_BOUND {
        return false;
    }
    if lo == hi {
        let mut terms = vec![(var.to_string(), 1)];
        if lo != 0 {
            terms.push((g.to_string(), -lo));
        }
        if let Ok(made) = row(terms, 0, Some(0), eq_reason, names, "", "") {
            constraints.add_row(made);
            return true;
        }
        return false;
    }
    let mut lo_terms = vec![(var.to_string(), 1)];
    if lo != 0 {
        lo_terms.push((g.to_string(), -lo));
    }
    let mut hi_terms = vec![(var.to_string(), -1)];
    if hi != 0 {
        hi_terms.push((g.to_string(), hi));
    }
    if let (Ok(r_lo), Ok(r_hi)) = (
        row(lo_terms, 0, None, lo_reason, names, "", ""),
        row(hi_terms, 0, None, hi_reason, names, "", ""),
    ) {
        constraints.add_row(r_lo);
        constraints.add_row(r_hi);
        return true;
    }
    false
}

fn add_local_edges_and_sums<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    frozen: &mut Constraints<S>,
    uncond: &Uncond,
    local: &Local<S>,
    private: &BTreeSet<String>,
) -> Result<(), Error> {
    let g = &local.guard;
    for e in &local.edges {
        // Base-via `$room.*`/`$pad.*` `edge_bounds` are superseded by the
        // exact reconciled option equalities and widened bounds installed
        // after merging all site overrides.
        if e.reason.ends_with(" by its cuts")
            && (((e.before.starts_with("$room.") || e.before.starts_with("$pad."))
                && !private.contains(&e.before))
                || ((e.after.starts_with("$room.") || e.after.starts_with("$pad."))
                    && !private.contains(&e.after)))
        {
            continue;
        }
        guarded_edge(constraints, frozen, uncond, g, private, e)?;
    }
    for r in &local.sums {
        let known = r.terms.iter().all(|(v, _)| uncond.variables.contains(v));
        if known && uncond.sums.contains(&crate::site_locals::row_key(r)) {
            continue;
        }
        let mut made = r.clone();
        if made.enforcement.is_some() {
            return Err(fault(format!(
                "{}: an alternative's row enforced before its site's binary: a fault of the \
                 lowering's own, not of the request",
                r.reason
            )));
        }
        made.enforcement = Some((g.clone(), false));
        constraints.add_row(made);
    }
    Ok(())
}

fn bound_private_vars<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    bounds: &mut GridBounds<'_, S>,
    private: &BTreeSet<String>,
    g: &str,
    site_names: &[String],
    reach: Option<i128>,
) -> Result<(), Error> {
    for v in private {
        if metric::binary(v) {
            continue;
        }
        let found_bounds = match (bounds.of(v)?, reach) {
            ((Some(lo), Some(hi)), _) => Some((lo, hi)),
            ((Some(lo), None), Some(r)) => Some((lo, r.max(lo))),
            ((None, Some(hi)), Some(r)) => Some(((-r).min(hi), hi)),
            ((None, None), Some(r)) => Some((-r, r)),
            (_, None) => None,
        };
        let bounded = found_bounds.is_some_and(|(lo, hi)| {
            try_add_lp_bounds(
                constraints,
                v,
                g,
                lo,
                hi,
                &format!("{v} at {lo} when drawn, 0 otherwise"),
                &format!("{v} lower bound when drawn, 0 otherwise"),
                &format!("{v} upper bound when drawn, 0 otherwise"),
                site_names,
            )
        });
        if !bounded {
            constraints.add_row(
                row(
                    vec![(v.clone(), 1)],
                    0,
                    Some(0),
                    &format!("{v} at 0 where its alternative isn't drawn"),
                    site_names,
                    "",
                    "",
                )?
                .with_enforcement(g.to_string(), true),
            );
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_objective_deltas<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    bounds: &mut GridBounds<'_, S>,
    uncond: &Uncond,
    local: &Local<S>,
    g: &str,
    site: &str,
    site_names: &[String],
    n: usize,
) -> Result<(), Error> {
    let grid = i128::from(constraints.grid);
    for (which, own, base) in [
        ("length", &local.objective, &uncond.objective),
        ("extent", &local.extent, &uncond.extent),
    ] {
        let mut terms: Vec<(String, i128)> = Vec::new();
        let mut fixed: i128 = 0;
        let mut names: BTreeSet<&String> = own.iter().map(|(v, _)| v).collect();
        names.extend(base.iter().map(|(v, _)| v));
        for v in names {
            if v.starts_with("$box.") {
                continue;
            }
            let d = own.get(v.as_str()).copied().unwrap_or(0)
                - base.get(v.as_str()).copied().unwrap_or(0);
            if d == 0 {
                continue;
            }
            if let Some(&at) = constraints.pinned.get(v.as_str()) {
                fixed += i128::from(d) * i128::from(at);
            } else {
                terms.push((v.clone(), -i128::from(d)));
            }
        }
        let fixed_units = exact::floor_div_wide(fixed, grid);
        if terms.is_empty() && fixed_units == 0 {
            continue;
        }
        let mut lo_tot: Option<i128> = Some(fixed_units);
        let mut hi_tot: Option<i128> = Some(fixed_units);
        for (v, neg_d) in &terms {
            let d = -*neg_d;
            let (v_lo, v_hi) = bounds.of(v)?;
            let (t_lo, t_hi) = if d > 0 {
                (v_lo.map(|x| x * d), v_hi.map(|x| x * d))
            } else {
                (v_hi.map(|x| x * d), v_lo.map(|x| x * d))
            };
            lo_tot = lo_tot.zip(t_lo).map(|(a, b)| a + b);
            hi_tot = hi_tot.zip(t_hi).map(|(a, b)| a + b);
        }
        let total = format!("$site_{which}.{n}");
        let total_bounded = lo_tot.zip(hi_tot).is_some_and(|(lo, hi)| {
            try_add_lp_bounds(
                constraints,
                &total,
                g,
                lo,
                hi,
                &format!("the {which} that site {site}'s alternative adds"),
                &format!("lower bound on {which} that site {site}'s alternative adds"),
                &format!("upper bound on {which} that site {site}'s alternative adds"),
                site_names,
            )
        });
        if !total_bounded || lo_tot != hi_tot {
            terms.push((total.clone(), 1));
            constraints.add_row(
                row(
                    terms,
                    fixed_units,
                    Some(fixed_units),
                    &format!("the {which} that site {site}'s alternative adds"),
                    site_names,
                    "",
                    "",
                )?
                .with_enforcement(g.to_string(), false),
            );
        }
        if !total_bounded {
            constraints.add_row(
                row(
                    vec![(total.clone(), 1)],
                    0,
                    Some(0),
                    &format!("no {which} where site {site}'s alternative isn't drawn"),
                    site_names,
                    "",
                    "",
                )?
                .with_enforcement(g.to_string(), true),
            );
        }
        constraints.auxiliary.insert(total.clone());
        let map = if which == "length" {
            &mut constraints.objective
        } else {
            &mut constraints.extent
        };
        *map.setdefault(total, || 0) += 1;
    }
    Ok(())
}

fn local_rows<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    frozen: &mut Constraints<S>,
    uncond: &Uncond,
    local: &mut Local<S>,
    private: &BTreeSet<String>,
    n: usize,
    reach: Option<i128>,
) -> Result<(), Error> {
    let g = local.guard.clone();
    let site = local.choice[0].0.clone();
    let site_names = [site.clone()];
    add_local_edges_and_sums(constraints, frozen, uncond, local, private)?;
    let mut probe = local.probe.take();
    {
        let mut bounds = GridBounds::new(
            probe.as_mut(),
            constraints.pinned.clone(),
            i128::from(constraints.grid),
        );
        bound_private_vars(constraints, &mut bounds, private, &g, &site_names, reach)?;
        add_objective_deltas(
            constraints,
            &mut bounds,
            uncond,
            local,
            &g,
            &site,
            &site_names,
            n,
        )?;
    }
    local.probe = probe;
    if constraints.cell_box.is_empty() && !local.cell_box.is_empty() {
        constraints.cell_box = local.cell_box.clone();
        for (map, own) in [
            (&mut constraints.objective, &local.objective),
            (&mut constraints.extent, &local.extent),
        ] {
            for (v, k) in own.iter() {
                if v.starts_with("$box.") && !map.contains_key(v.as_str()) {
                    map.insert(v.clone(), *k);
                }
            }
        }
        for (v, _) in local.cell_box.iter() {
            constraints.variables.insert(v.clone());
        }
    }
    let have: HashSet<String> = constraints.ties.iter().cloned().collect();
    for t in &local.ties {
        if !have.contains(t) {
            constraints.ties.push(t.clone());
        }
    }
    Ok(())
}

/// Extracted per-live-alternative probes, owned shapes, and guarded keep-off
/// result.
pub(super) struct KeepOffState<S: Solver + Clone> {
    pub(super) probes: Vec<Constraints<S>>,
    pub(super) probe_of: HashMap<usize, usize>,
    pub(super) owned: Vec<(usize, Vec<(Footprint, bool)>)>,
    pub(super) kept: GuardedKeptOff,
}

/// Take each live alternative's difference probe and owned footprint/room list
/// so `locals` becomes immutable for the remaining phases.
#[allow(clippy::type_complexity)]
pub(super) fn extract_probes<S: Solver + Clone>(
    locals: &mut [Local<S>],
    live: &[usize],
) -> (
    Vec<Constraints<S>>,
    HashMap<usize, usize>,
    Vec<(usize, Vec<(Footprint, bool)>)>,
) {
    let mut probes: Vec<Constraints<S>> = Vec::with_capacity(live.len());
    let mut probe_of: HashMap<usize, usize> = HashMap::with_capacity(live.len());
    let mut owned: Vec<(usize, Vec<(Footprint, bool)>)> = Vec::with_capacity(live.len());
    for &n in live {
        probe_of.insert(n, probes.len());
        probes.push(
            locals[n]
                .probe
                .take()
                .expect("a live alternative's differences"),
        );
        let l = &locals[n];
        let shapes = l
            .footprints
            .iter()
            .map(|f| (f.clone(), false))
            .chain(l.rooms.iter().map(|f| (f.clone(), true)))
            .collect();
        owned.push((n, shapes));
    }
    (probes, probe_of, owned)
}

/// Run `keep_off_guarded` across `D_uncond` and every live site alternative.
pub(super) fn apply_keep_off<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    found: &mut Assembled<'_, '_, S>,
    mut probes: Vec<Constraints<S>>,
    probe_of: HashMap<usize, usize>,
    owned: Vec<(usize, Vec<(Footprint, bool)>)>,
) -> Result<KeepOffState<S>, Error> {
    let read = ctx.read;
    let held_rows = ctx.held_rows;
    let crossings = classifying(
        &read.graph,
        None,
        &held_rows.row_names,
        &held_rows.free_rows,
    );
    let mut routing = found.footprints.clone();
    routing.extend(found.pad_sets.rooms());
    let before = Before {
        shapes: &read.base_shapes,
        moves: Moves {
            rows: &held_rows.shape_rows,
            tops: &held_rows.shape_tops,
            frames: &held_rows.shape_frames,
        },
        rows_at: &held_rows.rows_at,
        objects: &read.objects,
    };
    let kept = {
        let mut footprints = Vec::new();
        for (n, shapes) in &owned {
            for (f, _) in shapes {
                footprints.push(GuardedFootprint {
                    footprint: f,
                    guard: &ctx.locals[*n].guard,
                    site: &ctx.locals[*n].choice[0].0,
                    context: probe_of[n],
                });
            }
        }
        let mut guarded = Guarded {
            footprints,
            probes: &mut probes,
            bound_lines: Some(&ctx.given.request.placed.bound_lines),
            correspondences: Some(ctx.given.sites.graph.correspondences.len()),
        };
        kept_off_guarded(
            read.request,
            &read.graph,
            &mut found.constraints,
            &routing,
            &mut guarded,
            &before,
            crossings,
            ctx.given.tech,
        )?
    };
    Ok(KeepOffState {
        probes,
        probe_of,
        owned,
        kept,
    })
}

#[cfg(test)]
#[path = "locals_tests.rs"]
mod tests;
