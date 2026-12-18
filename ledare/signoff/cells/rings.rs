// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of what the cells draw of their own and record of their rings, on
//! their crates, read of the cells' tree (proposals/done/layout_in_rust.md, step
//! 15g5): the guard rings (the crate `guard_rings`; its Python, guard_rings.py,
//! deleted with step 15j), each ring's checks asked in turn of the cell's
//! shapes flat, each net as `Nets` names it, and of the rules that `Cells`
//! holds, where the Python first asked for them; the well bias's second rings
//! (`well_bias::ring_findings` and `second_rings`), of what each cell records
//! of its rings; and the U-shaped diffusion (the crate `u_shaped_diffusion`),
//! of the top's own COMP and fingers.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use cell_rust_proto::ledare::{GuardRing, TapRow, cell};
use cell_tree::{At, Nets};
use devices::primitives;
use geometry::{Rect, Transform};
use report_rust_proto::ledare::SignoffFinding;
use signoff_rust_proto::ledare::{GuardRings, UShapedDiffusion, WellBias};
use tech::Tech;

use super::{Cells, Failure, Paths, Placed};

#[cfg(test)]
#[path = "rings_tests.rs"]
mod tests;

/// The layers whose shapes the guard rings read (guard_rings.rs): a ring's
/// taps, contacts and metal, and what a strip beside it keeps its spaces
/// from, diffusion, poly and the n-wells; a shape of another layer changes
/// no finding.
const READ: [&str; 6] = ["tap", "contact", "m1", "diff", "poly", "nwell"];

/// The layers of COMP, which merge into one piece where they touch.
const COMP: [&str; 2] = ["diff", "tap"];

/// The PDK as the guard rings ask it, of the cells' rules: a rule's values by
/// its name, as the guard rings' Python's `_Pdk.rule` read them of `Tech`, each
/// asked once and its answer kept, and how many contacts fit in a region, as
/// its `_fit` counted `primitives.cuts`; the failure that it last refused with
/// held for the check's caller.
struct Rules<'t> {
    tech: &'t Tech,
    asked: HashMap<String, Result<Vec<i128>, Failure>>,
    failed: Option<Failure>,
}

impl<'t> Rules<'t> {
    fn new(tech: &'t Tech) -> Self {
        Rules {
            tech,
            asked: HashMap::new(),
            failed: None,
        }
    }

    /// The failure of a check that `refused`: the rules' own where they
    /// refused, else the check's.
    fn failure(&mut self, refused: guard_rings::Error) -> Failure {
        match refused {
            guard_rings::Error::Raised => self
                .failed
                .take()
                .unwrap_or_else(|| Failure::Unread("the PDK refused a rule".to_string())),
            refused => Failure::Rings(refused),
        }
    }
}

impl guard_rings::Pdk for Rules<'_> {
    fn rule(&mut self, name: &str) -> Result<Vec<i128>, guard_rings::Error> {
        let tech = self.tech;
        let got = self
            .asked
            .entry(name.to_owned())
            .or_insert_with(|| rule(tech, name));
        match got {
            Ok(values) => Ok(values.clone()),
            Err(failure) => {
                self.failed = Some(failure.clone());
                Err(guard_rings::Error::Raised)
            }
        }
    }

    fn fit(&mut self, region: &Rect, space: Option<i128>) -> Result<i128, guard_rings::Error> {
        fit(self.tech, region, space).map_err(|failure| {
            self.failed = Some(failure);
            guard_rings::Error::Raised
        })
    }
}

/// A rule's values by its name, as the guard rings' Python's `_Pdk.rule` read
/// them: a tap's enclosure of a contact, its ends then its sides; a contact's
/// size and space; a ring's column's contacts' space, none where they keep
/// their own, and their gap from its tap rows', of its rows of contacts; m1's
/// width and space; a layer's enclosure of another, on its sides; and the space
/// between two layers (`space`).
fn rule(tech: &Tech, name: &str) -> Result<Vec<i128>, Failure> {
    let wide = i128::from;
    let rows = |count: &str| -> Result<i64, Failure> {
        count
            .parse::<i64>()
            .map_err(|_| Failure::Key(name.to_string()))
    };
    if name == "enclosure tap contact" {
        let e = tech.enclosure("tap", "contact")?;
        return Ok(vec![wide(e.ends), wide(e.sides)]);
    }
    if name == "cut contact" {
        let c = tech.cut("contact")?;
        return Ok(vec![wide(c.size_nm), wide(c.space_nm)]);
    }
    if let Some(count) = name.strip_prefix("ring space ") {
        let space = primitives::ring_space(tech, rows(count)?).map_err(Failure::Drawn)?;
        return Ok(space.map(wide).into_iter().collect());
    }
    if let Some(count) = name.strip_prefix("ring gap ") {
        let gap = primitives::ring_gap(tech, rows(count)?).map_err(Failure::Drawn)?;
        return Ok(vec![wide(gap)]);
    }
    if name == "width m1" {
        return Ok(vec![wide(tech.width("m1")?)]);
    }
    if name == "space m1" {
        return Ok(vec![wide(tech.layer("m1")?.min_space_nm)]);
    }
    match name.split(' ').collect::<Vec<_>>().as_slice() {
        ["enclosure", layer, other] => Ok(vec![wide(tech.enclosure(layer, other)?.sides)]),
        ["space", a, b] => Ok(vec![wide(space(tech, a, b)?)]),
        _ => Err(Failure::Key(name.to_string())),
    }
}

/// The space that the PDK keeps between layers `a` and `b`, either way round,
/// of one layer its least space; 0 where it states none, a rule's error
/// (TechError) read as none, as the guard rings' Python's `_space` caught it.
fn space(tech: &Tech, a: &str, b: &str) -> Result<i64, Failure> {
    if a == b {
        return Ok(tech.layer(a)?.min_space_nm);
    }
    for (layer, other) in [(a, b), (b, a)] {
        match tech.space(layer, Some(other)) {
            Ok(space) => return Ok(space),
            Err(tech::Error::Rules(_)) => {}
            Err(failure) => return Err(failure.into()),
        }
    }
    Ok(0)
}

/// How many contacts fit in `region`, as the guard rings' Python's `_fit`
/// counted them: the region made as Python's `Rect` made it, refused where
/// empty; none where it has no width or height; else the descriptor's largest
/// array, or, given `space`, the most that keep it both ways.
fn fit(tech: &Tech, region: &Rect, space: Option<i128>) -> Result<i128, Failure> {
    let region =
        Rect::checked(region.x0, region.y0, region.x1, region.y1).map_err(Failure::Empty)?;
    let (width, height) = region.spans();
    if width <= 0 || height <= 0 {
        return Ok(0);
    }
    let space = space
        .map(|space| i64::try_from(space).map_err(|_| Failure::Overflow))
        .transpose()?;
    within_64_bits(tech, &region, space)?;
    let cuts = primitives::cuts(tech, "contact", &region, "", space).map_err(Failure::Drawn)?;
    Ok(cuts.len() as i128)
}

/// Refuses `region` past 64 bits where `primitives::cuts`' arithmetic of it
/// would pass them, as the other refusals past 64 bits are refused
/// (OverflowError): its width and height, its contacts' pitch and the
/// lengths that they make at `space` apart, or the contact's space, or its
/// array's, and their spans, from the region's centre, on the grid, and
/// the first cut's and the last's edges, low and high, which bound every
/// other's whatever the pitch's sign; each sum and product as the primitive
/// makes it, of 128 bits. A region that the primitive refuses itself, of no contact, a pitch
/// of 0 or a grid that the rules refuse, is left to it.
fn within_64_bits(tech: &Tech, region: &Rect, space: Option<i64>) -> Result<(), Failure> {
    let Ok(c) = tech.cut("contact") else {
        return Ok(());
    };
    let fits = |v: i128| {
        if i64::try_from(v).is_ok() {
            Ok(v)
        } else {
            Err(Failure::Overflow)
        }
    };
    // Python's floor division, as the primitive's `floor` divides; None
    // where it refuses a divisor of 0.
    let floor = |a: i128, b: i128| -> Result<Option<i128>, Failure> {
        if b == 0 {
            return Ok(None);
        }
        let q = fits(a / b)?;
        Ok(Some(if a % b != 0 && (a < 0) != (b < 0) {
            q - 1
        } else {
            q
        }))
    };
    let (width, height) = region.spans();
    let (width, height) = (fits(width)?, fits(height)?);
    let size = i128::from(c.size_nm);
    let counts = |space: i128| -> Result<Option<(i128, i128)>, Failure> {
        let pitch = fits(size + space)?;
        let (Some(columns), Some(rows)) = (
            floor(fits(width + space)?, pitch)?,
            floor(fits(height + space)?, pitch)?,
        ) else {
            return Ok(None);
        };
        Ok(Some((columns.max(1), rows.max(1))))
    };
    let found = match space {
        Some(space) => counts(i128::from(space))?.map(|n| (i128::from(space), n)),
        None => match counts(i128::from(c.space_nm))? {
            Some((columns, rows))
                if c.array_space_nm != 0 && columns.min(rows) >= i128::from(c.array_cuts) =>
            {
                let space = i128::from(c.array_space_nm);
                counts(space)?.map(|n| (space, n))
            }
            counted => counted.map(|n| (i128::from(c.space_nm), n)),
        },
    };
    let Some((space, (columns, rows))) = found else {
        return Ok(());
    };
    let pitch = fits(size + space)?;
    for (count, centre) in [(columns, region.cx()), (rows, region.cy())] {
        let span = fits(fits(count * size)? + fits((count - 1) * space)?)?;
        let Some(half) = floor(span, 2)? else {
            return Ok(());
        };
        let start = fits(i128::from(centre) - half)?;
        let Ok(snapped) = tech.snap_down(start as i64) else {
            return Ok(());
        };
        // The first cut's and the last's edges, low and high, which bound
        // every other's whatever the pitch's sign.
        for i in [0, count - 1] {
            let low = fits(i128::from(snapped) + fits(i * pitch)?)?;
            fits(low + size)?;
        }
    }
    Ok(())
}

/// The middle of `ring`'s `side`, its taps', in um, in the top cell's frame,
/// its frame placed there by `placed`, none of the top's own; refused, as a
/// frame's shapes are, past 64 bits.
fn side_middle(
    ring: &guard_rings::Ring,
    side: &str,
    placed: Option<&Transform>,
) -> Result<Option<(f64, f64)>, Failure> {
    let taps = match side {
        "top" => ring.top,
        "bottom" => ring.bottom,
        "left" => ring.left,
        _ => ring.right,
    };
    let taps = match placed {
        None => taps,
        Some(placed) => placed
            .checked_rect(&taps)
            .ok_or(Failure::Rings(guard_rings::Error::PastBits))?,
    };
    let middle =
        |a: i64, b: i64| python_format::true_divide_wide(i128::from(a) + i128::from(b), 2000);
    Ok(Some((middle(taps.x0, taps.x1), middle(taps.y0, taps.y1))))
}

/// A ring as the crate reads it, of what a cell records.
fn ring_of(ring: &GuardRing) -> guard_rings::Ring {
    guard_rings::Ring {
        net: ring.net.clone(),
        well: ring.well,
        top: cell_tree::rect(ring.top.as_option()),
        bottom: cell_tree::rect(ring.bottom.as_option()),
        left: cell_tree::rect(ring.left.as_option()),
        right: cell_tree::rect(ring.right.as_option()),
        contact_rows: i128::from(ring.contact_rows),
    }
}

/// The tap rows that a cell records, each its tap and its rail's height, as
/// the crate reads them.
fn tap_rows(rows: &[TapRow]) -> Vec<guard_rings::TapRow> {
    rows.iter()
        .map(|row| guard_rings::TapRow {
            tap: cell_tree::rect(row.tap.as_option()),
            rail_height: i128::from(row.rail_height_nm),
        })
        .collect()
}

/// A guard ring's finding (the guard rings' Python's `_finding`): of a side's
/// contacts, those that it holds as its value and those that fit as its least;
/// of another, no figure; at `at`, in um, where it is a side's.
fn ring_finding(
    hazard: &GuardRings,
    item: String,
    context: String,
    contacts: Option<(i128, i128)>,
    at: Option<(f64, f64)>,
) -> SignoffFinding {
    let mut finding = SignoffFinding {
        hazard: "guard_rings".to_string(),
        item,
        x_um: at.map(|(x, _)| x),
        y_um: at.map(|(_, y)| y),
        source: hazard.source.clone(),
        guideline: hazard.guideline,
        context,
        ..Default::default()
    };
    if let Some((value, limit)) = contacts
        && limit != 0
    {
        finding.value = value as f64;
        finding.limit = limit as f64;
        finding.at_least = true;
        finding.ratio = if value != 0 {
            python_format::true_divide_wide(limit, value)
        } else {
            f64::INFINITY
        };
        finding.unit = "contacts".to_string();
    }
    finding
}

impl Cells {
    /// How many rings of the block the guard rings hold (the guard rings'
    /// Python's `held`): its own, and those of the subcells that its drawing
    /// flattened.
    pub fn guard_rings_held(&self) -> usize {
        let geometry = self.tree.geometry(0);
        geometry.guard_rings.len()
            + geometry
                .subcells
                .iter()
                .map(|s| s.guard_rings.len())
                .sum::<usize>()
    }

    /// The PDK as the guard rings ask it, of the cells' rules: what the check
    /// counts a ring's contacts by (`guard_rings::contacts`), for the tests
    /// that count a side's contacts and those that fit, which no finding
    /// gives where they are as many.
    pub fn guard_ring_rules(&self) -> impl guard_rings::Pdk + '_ {
        Rules::new(&self.tech)
    }

    /// The guard rings' findings (the guard rings' Python's `findings`) by
    /// `hazard`: each stated ring's sides short of the contacts that fit, its
    /// metal open, and its sides with room for wider metal or another row of
    /// contacts, the cell's own rings in its frame, within its bounding box, by
    /// its tap rows, then each flattened subcell's in its own, named by its
    /// path; none where the PDK doesn't answer the hazard by its rules or the
    /// block states no ring. A side's finding is at the middle of the side's
    /// taps, in the top cell's frame, so that the sign-off view can show it;
    /// one of the ring's metal, around all its sides, has no point.
    pub fn guard_rings(&self, hazard: &GuardRings) -> Result<Vec<SignoffFinding>, Failure> {
        use signoff_rust_proto::ledare::guard_rings::Answer;
        if !matches!(hazard.answer, Some(Answer::Limits(_))) || self.guard_rings_held() == 0 {
            return Ok(Vec::new());
        }
        let geometry = self.tree.geometry(0);
        let framed = geometry.subcells.iter().any(|s| !s.guard_rings.is_empty());
        // The shapes of the layers that the check reads, and of the others
        // their rectangles alone, which a subcell's frame takes back as it
        // took every shape, where one has rings.
        let mut read: Vec<Placed> = Vec::new();
        let mut others: Vec<Rect> = Vec::new();
        let mut paths = Paths::default();
        for shape in self.tree.flat(0) {
            let shape = shape?;
            if READ.contains(&shape.message(&self.tree).layer.as_str()) {
                read.push(Placed {
                    path: paths.of(&shape.path),
                    cell: shape.cell,
                    shape: shape.shape,
                    rect: shape.rect,
                    serial: shape.serial,
                });
            } else if framed {
                others.push(shape.rect);
            }
        }
        let nets = Nets::new(&self.tree, 0, self.package()?);
        let mut shapes: Vec<guard_rings::Shape> = Vec::with_capacity(read.len());
        // Each run of shapes of one path names its nets of one placement.
        let mut placement: Option<(&Arc<str>, At<'_>)> = None;
        for placed in &read {
            if !matches!(&placement, Some((path, _)) if Arc::ptr_eq(path, &placed.path)) {
                placement = Some((&placed.path, nets.at(&placed.path)));
            }
            let Some((_, at)) = &placement else {
                continue;
            };
            let message = placed.message(&self.tree);
            shapes.push(guard_rings::Shape {
                layer: message.layer.clone(),
                rect: placed.rect,
                net: at.net(&message.net),
            });
        }
        drop(read);
        let mut rules = Rules::new(&self.tech);
        let bound = self.bounds(0)?;
        let mut found = self.ring_findings(
            &mut rules,
            hazard,
            &geometry.guard_rings,
            &shapes,
            &bound,
            &tap_rows(&geometry.tap_rows),
            "",
            None,
        )?;
        for scope in &geometry.subcells {
            if scope.guard_rings.is_empty() {
                continue;
            }
            let placed = Transform {
                x: scope.x,
                y: scope.y,
                rotation: scope.rotation,
                mirror: scope.mirror,
            };
            let framed =
                guard_rings::frame(shapes.clone(), Some(placed)).map_err(Failure::Rings)?;
            // The shapes that the check doesn't read are taken back too, as
            // the Python took them, refused past 64 bits.
            let back = placed
                .checked_inverse()
                .ok_or(Failure::Rings(guard_rings::Error::PastBits))?;
            if others.iter().any(|r| back.checked_rect(r).is_none()) {
                return Err(Failure::Rings(guard_rings::Error::PastBits));
            }
            found.extend(self.ring_findings(
                &mut rules,
                hazard,
                &scope.guard_rings,
                &framed,
                &cell_tree::rect(scope.r#box.as_option()),
                &tap_rows(&scope.tap_rows),
                &format!("{}/", scope.path),
                Some(placed),
            )?);
        }
        Ok(found)
    }

    /// The findings of `rings`, of `shapes` in their frame within `bound`, by
    /// the frame's tap rows `rows`, each named after `prefix`, each ring's
    /// checks asked in turn and worded as the guard rings' Python's `_findings`
    /// worded them; a side's at the middle of its taps, in the top cell's
    /// frame, the frame placed there by `placed`, none of the top's own.
    #[allow(clippy::too_many_arguments)]
    fn ring_findings(
        &self,
        rules: &mut Rules<'_>,
        hazard: &GuardRings,
        rings: &[GuardRing],
        shapes: &[guard_rings::Shape],
        bound: &Rect,
        rows: &[guard_rings::TapRow],
        prefix: &str,
        placed: Option<Transform>,
    ) -> Result<Vec<SignoffFinding>, Failure> {
        let Some(signoff_rust_proto::ledare::guard_rings::Answer::Limits(limits)) = &hazard.answer
        else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        for ring in rings {
            let name = format!("{prefix}{}", ring.name);
            let held = ring_of(ring);
            let at = |side: &str| side_middle(&held, side, placed.as_ref());
            let contacts =
                guard_rings::contacts(rules, &held, shapes).map_err(|e| rules.failure(e))?;
            for (side, drawn, fits) in contacts {
                if drawn < fits {
                    found.push(ring_finding(
                        hazard,
                        signoff_checks::item_keys::format_ring_side_finding(
                            &name,
                            side,
                            signoff_checks::item_keys::RING_CONTACTS,
                        ),
                        format!(
                            "its {side} side holds {drawn} contacts where {fits} fit; {} asks \
                             for as many as fit",
                            limits.contacts
                        ),
                        Some((drawn, fits)),
                        at(side)?,
                    ));
                }
            }
            if !guard_rings::closed(&held, shapes).map_err(Failure::Rings)? {
                found.push(ring_finding(
                    hazard,
                    signoff_checks::item_keys::format_ring_metal(&name),
                    format!(
                        "its m1 on {} isn't closed around its rows; {} asks for its metal at \
                         its widest",
                        ring.net, limits.contacts
                    ),
                    None,
                    None,
                ));
            }
            let widths = guard_rings::widths(rules, &held, shapes, bound, rows)
                .map_err(|e| rules.failure(e))?;
            for (side, place) in widths {
                let said = if place == guard_rings::MISSING {
                    format!(
                        "its {side} side's m1 doesn't run over its tap along its whole span, so \
                         its width can't be held"
                    )
                } else {
                    format!(
                        "the cell leaves room {place} its {side} side's m1 for a strip of m1's \
                         least width, {} um",
                        python_format::format_g(python_format::true_divide(
                            self.tech.width("m1")?,
                            1000
                        ))
                    )
                };
                found.push(ring_finding(
                    hazard,
                    signoff_checks::item_keys::format_ring_side_finding(
                        &name,
                        side,
                        signoff_checks::item_keys::RING_WIDTH,
                    ),
                    format!(
                        "{said}; {} asks for its metal at its widest",
                        limits.contacts
                    ),
                    None,
                    at(side)?,
                ));
            }
            let rooms =
                guard_rings::rooms(rules, &held, shapes, bound).map_err(|e| rules.failure(e))?;
            for (side, place) in rooms {
                found.push(ring_finding(
                    hazard,
                    signoff_checks::item_keys::format_ring_side_finding(
                        &name,
                        side,
                        signoff_checks::item_keys::RING_ROOM,
                    ),
                    format!(
                        "the cell leaves room {place} its {side} side for another row of \
                         contacts; {} asks for a ring widened where the layout leaves room",
                        limits.room
                    ),
                    None,
                    at(side)?,
                ));
            }
        }
        Ok(found)
    }

    /// The bounding box of the cell made at `at`, of its shapes', its pins'
    /// and its placed cells' boxes where they stand, as `Cell.bbox` bounds
    /// them, each cell's found once, by a walk of a stack of the cells
    /// open; refused, as the Python refused it, past 64 bits (OverflowError)
    /// and of a cell that bounds nothing (CellError).
    pub fn bounds(&self, at: usize) -> Result<Rect, Failure> {
        let cells = self.tree.cells();
        let mut found: Vec<Option<Rect>> = vec![None; cells.len()];
        // Each cell open, with the boxes found of it so far and its next
        // instance.
        let mut open: Vec<(usize, Vec<Rect>, usize)> = vec![(at, self.own_boxes(at), 0)];
        while let Some(&(cell, _, next)) = open.last() {
            if let Some(instance) = cells[cell].instances.get(next) {
                match found[instance.cell] {
                    Some(child) => {
                        let moved = instance
                            .transform
                            .checked_rect(&child)
                            .ok_or(Failure::Overflow)?;
                        if let Some((_, boxes, next)) = open.last_mut() {
                            boxes.push(moved);
                            *next += 1;
                        }
                    }
                    // The instance is asked again once its cell is bounded.
                    None => open.push((instance.cell, self.own_boxes(instance.cell), 0)),
                }
                continue;
            }
            let Some((cell, boxes, _)) = open.pop() else {
                break;
            };
            let bounds = Rect::bounding(boxes)
                .ok_or_else(|| Failure::CellEmpty(self.tree.name(cell).to_string()))?;
            #[cfg(test)]
            super::BOUNDED.with(|bounded| bounded.set(bounded.get() + 1));
            found[cell] = Some(bounds);
        }
        found[at].ok_or_else(|| Failure::CellEmpty(self.tree.name(at).to_string()))
    }

    /// The boxes of the cell made at `at`'s own shapes and pins, a cell
    /// drawn elsewhere's pins.
    fn own_boxes(&self, at: usize) -> Vec<Rect> {
        let mut boxes = self.tree.cells()[at].rects.clone();
        let pins = match &self.tree.message(at).body {
            Some(cell::Body::Geometry(geometry)) => &geometry.pins,
            Some(cell::Body::ExternalGds(external)) => &external.pins,
            _ => return boxes,
        };
        boxes.extend(pins.iter().map(|pin| cell_tree::rect(pin.rect.as_option())));
        boxes
    }

    /// What each cell made records of its guard rings, as the well bias's Python
    /// `_cells` gave them: its name, its own rings, its subcells' by their
    /// paths, and its instances by the cells' places.
    fn bias_cells(&self) -> Vec<well_bias::Cell> {
        let ring = |r: &GuardRing| well_bias::GuardRing {
            name: r.name.clone(),
            net: r.net.clone(),
            well: r.well,
            around: r.around.clone(),
        };
        (0..self.tree.cells().len())
            .map(|at| {
                let geometry = self.tree.geometry(at);
                well_bias::Cell {
                    name: self.tree.name(at).to_string(),
                    guard_rings: geometry.guard_rings.iter().map(ring).collect(),
                    subcells: geometry
                        .subcells
                        .iter()
                        .map(|s| (s.path.clone(), s.guard_rings.iter().map(ring).collect()))
                        .collect(),
                    instances: self.tree.cells()[at]
                        .instances
                        .iter()
                        .map(|i| (i.name.clone(), i.cell))
                        .collect(),
                }
            })
            .collect()
    }

    /// The well bias's findings of the second rings (the crate's
    /// `ring_findings`) by `hazard`; none where the PDK doesn't answer the
    /// hazard by its rules.
    pub fn well_bias_rings(&self, hazard: &WellBias) -> Result<Vec<SignoffFinding>, Failure> {
        use signoff_rust_proto::ledare::well_bias::Answer;
        if !matches!(hazard.answer, Some(Answer::Limits(_))) {
            return Ok(Vec::new());
        }
        let package = self.package()?;
        well_bias::ring_findings(&self.bias_cells(), package, hazard).map_err(Failure::Bias)
    }

    /// How many second rings the well bias holds (the crate's
    /// `second_rings`), of the circuit's modules by their names, the last
    /// of a name.
    pub fn second_rings(&self) -> Result<usize, Failure> {
        let package = self.package()?;
        let modules: HashMap<&str, &circuit_rust_proto::ledare::Module> = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        let cells = self.bias_cells();
        let rings = well_bias::second_rings(&cells, |name| modules.get(name).copied())
            .map_err(Failure::Bias)?;
        Ok(rings.len())
    }

    /// The top's own COMP, each rectangle with its net, in its drawing's
    /// order.
    fn own_comp(&self) -> Vec<(Rect, String)> {
        let geometry = self.tree.geometry(0);
        geometry
            .shapes
            .iter()
            .zip(&self.tree.cells()[0].rects)
            .filter(|(shape, _)| COMP.contains(&shape.layer.as_str()))
            .map(|(shape, rect)| (*rect, shape.net.clone()))
            .collect()
    }

    /// How many pieces of the top's own COMP the U-shaped diffusion holds
    /// (the U-shaped diffusion's Python's `held`).
    pub fn u_shaped_held(&self) -> usize {
        let comp: Vec<Rect> = self.own_comp().into_iter().map(|(r, _)| r).collect();
        u_shaped_diffusion::held(&comp)
    }

    /// The U-shaped diffusion's findings (the U-shaped diffusion's Python's
    /// `findings`) by `hazard`, of the top's own COMP and its own fingers'
    /// channels, each at the middle of its first U's floor, in the top
    /// cell's frame, of its devices that the circuit has (not a dummy that
    /// the cell draws) or its nets; none where the PDK doesn't answer the
    /// hazard by its rule.
    pub fn u_shaped_diffusion(
        &self,
        hazard: &UShapedDiffusion,
    ) -> Result<Vec<SignoffFinding>, Failure> {
        use signoff_rust_proto::ledare::u_shaped_diffusion::Answer;
        if !matches!(hazard.answer, Some(Answer::Limits(_))) {
            return Ok(Vec::new());
        }
        let own: Vec<(String, Rect)> = self
            .found()?
            .iter()
            .filter(|f| f.path.is_empty())
            .map(|f| (f.device.clone(), f.channel))
            .collect();
        // The devices of which every own finger is a dummy that the cell
        // draws: the circuit has none of them, so a finding doesn't name
        // them as devices.
        let circuits: HashSet<&str> = self
            .found()?
            .iter()
            .filter(|f| f.path.is_empty() && !f.dummy)
            .map(|f| f.device.as_str())
            .collect();
        let drawn: HashSet<String> = own
            .iter()
            .filter(|(device, _)| !circuits.contains(device.as_str()))
            .map(|(device, _)| device.clone())
            .collect();
        // The middle of a floor, in um, of its ends in nm, halved exactly.
        let middle =
            |a: i64, b: i64| python_format::true_divide_wide(i128::from(a) + i128::from(b), 2000);
        Ok(
            u_shaped_diffusion::findings_of(&self.own_comp(), &own, &drawn, hazard)
                .into_iter()
                .map(|f| {
                    let (start, end) = f.floor;
                    SignoffFinding {
                        hazard: "u_shaped_diffusion".to_string(),
                        item: f.item,
                        x_um: Some(middle(start.0, end.0)),
                        y_um: Some(middle(start.1, end.1)),
                        value: f.value as f64,
                        unit: "U".to_string(),
                        source: hazard.source.clone(),
                        guideline: hazard.guideline,
                        context: f.context,
                        devices: f.devices,
                        nets: f.nets,
                        ..Default::default()
                    }
                })
                .collect(),
        )
    }
}
