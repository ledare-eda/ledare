// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows that a symmetry statement of a frame makes each other's images,
//! held to be mirror images as drawn.

use std::collections::{BTreeMap, BTreeSet};

use devices::passives::Drawing;
use devices::{Rect, mos};

use super::{Given, Native, Placing, cell_name, refused};
use crate::declarations::{CellRow, RowImage, located};

/// That each two of the frame's `rows` that a symmetry statement of it
/// makes each other's images, `images` (declarations.proto's
/// `DeclaredFrame.images`), are rows of a capacitor, of capacitor units or
/// of resistors, and mirror images as drawn, of `drawings`, each passive
/// row's drawing by its name in its own coordinates: the one's shapes that
/// have a net, its conductors and cuts, turned top to bottom about the
/// middle of their box, and across x about the axis, x = 0, where the pair
/// is `across`, are the other's, by layer and box, each row's box taken
/// where it stands top to bottom. The markers, which have no net, aren't
/// compared, as gf180mcuD's `mim_l_mk` stands at y = 0 of every row of a
/// capacitor's drawing, so that two rows of one `contacts` side are images
/// under `mirror_y` (decisions/routing.md, "A row of a capacitor is drawn
/// as `passives.capacitor` draws one, ..."); and the nets are the rows'
/// pairs' check's (`rows_inputs::check_pairs_among`), as a mirrored row of
/// resistors' are ([`super::passive_rows::check_mirrored`]). Refused after the
/// upper row's source and its code, saying on which layers the two differ; a
/// pair of rows that aren't alike among capacitors/units or resistors, a row of
/// resistors paired with itself, or an index that the frame hasn't, after
/// `what`, the frame's call, as only a message written by hand holds one.
pub(super) fn check_images(
    given: &Given<'_>,
    rows: &[Native],
    images: &[RowImage],
    drawings: &[(String, Drawing)],
    what: &str,
) -> Placing<()> {
    for image in images {
        let (Some(a), Some(b)) = (rows.get(image.a), rows.get(image.b)) else {
            return refused(format!(
                "{what}: a symmetry statement makes its rows[{}] and rows[{}] each other's \
                 images, but it has {} rows",
                image.a,
                image.b,
                rows.len()
            ));
        };
        let source = |row: &Native| row.source().map(str::to_string);
        let alike = matches!(
            (a, b),
            (
                Native::Capacitors(_) | Native::CapacitorUnits(_),
                Native::Capacitors(_) | Native::CapacitorUnits(_),
            ) | (Native::Resistors(_), Native::Resistors(_))
                | (
                    Native::Cell(CellRow::Transistors(_)),
                    Native::Cell(CellRow::Transistors(_))
                )
        );
        if !alike {
            return refused(located(
                &source(a),
                &format!(
                    "{} and {}: {what}'s rows are made each other's images by a symmetry \
                     statement only where both are rows of a capacitor or of capacitor units, \
                     both are rows of resistors, or both are rows of transistors",
                    a.code(),
                    b.code()
                ),
            ));
        }
        if let (Native::Cell(CellRow::Transistors(ta)), Native::Cell(CellRow::Transistors(_))) =
            (a, b)
        {
            if image.a == image.b {
                return refused(located(
                    &source(a),
                    &format!(
                        "{} is its own image under a symmetry statement of its frame, but a row \
                         of transistors' sources and drains stand on one side ({}), so it can't \
                         be its own top-to-bottom image",
                        a.code(),
                        ta.sd.str().unwrap_or("up")
                    ),
                ));
            }
            // Checked on the placed MOSFET geometry in `finish_frame`
            // (`check_transistor_images`) once `built_cells` is drawn.
            continue;
        }
        if image.a == image.b
            && let Native::Resistors(r) = a
        {
            return refused(located(
                &source(a),
                &format!(
                    "{} is its own image under a symmetry statement of its frame, but a row of \
                     resistors' tap stands on one side ({}), so it can't be its own \
                     top-to-bottom image",
                    a.code(),
                    r.tap.str().unwrap_or("down")
                ),
            ));
        }
        // Two rows of resistors of different cells can share netted shapes
        // (heads and tap) while differing in marker or body layer; refuse
        // mismatched cells before comparing shapes.
        if let (Native::Resistors(ra), Native::Resistors(rb)) = (a, b)
            && let (Some(fa), Some(fb)) = (
                ra.left.first().and_then(|n| given.resistors.get(n)),
                rb.left.first().and_then(|n| given.resistors.get(n)),
            )
            && fa.cell != fb.cell
        {
            return refused(located(
                &source(a),
                &format!(
                    "{} and {}: a symmetry statement of {} makes them each other's images, \
                     but {} draws {} and {} draws {}, so their rows can't be images",
                    a.code(),
                    b.code(),
                    what,
                    a.name(),
                    fa.cell,
                    b.name(),
                    fb.cell
                ),
            ));
        }
        let body_layer = |row: &Native| -> Option<&str> {
            let Native::Resistors(r) = row else {
                return None;
            };
            let first = given.resistors.get(r.left.first()?)?;
            given
                .tech
                .pdk()
                .layout
                .resistors
                .iter()
                .find(|rule| rule.cell == first.cell)
                .map(|rule| rule.body.as_str())
        };
        // A row's shapes that have a net (plus the resistor body layer for a
        // row of resistors), by layer and box, with the box of them all.
        let netted = |row: &Native| -> Placing<(Vec<(String, Rect)>, Rect)> {
            let name = row.name();
            let drawing = drawings
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, d)| d)
                .expect("a passive row's drawing");
            let body = body_layer(row);
            let shapes: Vec<(String, Rect)> = drawing
                .shapes
                .iter()
                .filter(|s| !s.net.is_empty() || body == Some(s.layer.as_str()))
                .map(|s| (s.layer.clone(), s.rect))
                .collect();
            let bound = devices::bounding(shapes.iter().map(|(_, r)| *r))?;
            Ok((shapes, bound))
        };
        let (upper, over) = netted(a)?;
        let (lower, under) = netted(b)?;
        let turned: BTreeSet<(String, Rect)> = upper
            .iter()
            .map(|(layer, r)| {
                let (y0, y1) = (over.y1 - r.y1, over.y1 - r.y0);
                let (x0, x1) = if image.across {
                    (-r.x1, -r.x0)
                } else {
                    (r.x0, r.x1)
                };
                Ok((layer.clone(), Rect::checked(x0, y0, x1, y1)?))
            })
            .collect::<std::result::Result<_, geometry::Empty>>()?;
        let drawn: BTreeSet<(String, Rect)> = lower
            .iter()
            .map(|(layer, r)| {
                Ok((
                    layer.clone(),
                    Rect::checked(r.x0, r.y0 - under.y0, r.x1, r.y1 - under.y0)?,
                ))
            })
            .collect::<std::result::Result<_, geometry::Empty>>()?;
        if turned == drawn {
            continue;
        }
        let differing: BTreeSet<&str> = turned
            .symmetric_difference(&drawn)
            .map(|(layer, _)| layer.as_str())
            .collect();
        let how = if image.across {
            "turned top to bottom and across the axis"
        } else {
            "turned top to bottom"
        };
        // Of two rows of a capacitor, whether their sides and turns are
        // images: a drawing that is its own image top to bottom in its
        // netted shapes, turned t, has as image under mirror_y the same
        // side turned -t, or the other side turned 180 - t, and under a
        // half_turn the other side turned t, or the same side turned
        // t + 180.
        let orientation = |row: &Native| match row {
            Native::Capacitors(c) => Some((
                c.contacts.str().unwrap_or_default().to_string(),
                c.turned.first().map_or(0, |(_, t)| t.rem_euclid(360)),
            )),
            _ => None,
        };
        let flipped = |side: &str| if side == "left" { "right" } else { "left" };
        let oriented = match (orientation(a), orientation(b)) {
            (Some((side, turn)), Some(found)) => {
                let images = if image.across {
                    [
                        (flipped(&side).to_string(), turn),
                        (side.clone(), (turn + 180) % 360),
                    ]
                } else {
                    [
                        (side.clone(), (360 - turn) % 360),
                        (flipped(&side).to_string(), (540 - turn) % 360),
                    ]
                };
                Some(images.contains(&found))
            }
            _ => None,
        };
        // Of two rows of a capacitor, their capacitors' sizes and
        // multipliers, which differ before any orientation does.
        let sized = |row: &Native| match row {
            Native::Capacitors(c) => {
                c.names
                    .first()
                    .and_then(|n| given.capacitors.get(n))
                    .map(|found| {
                        let quarter = c
                            .turned
                            .first()
                            .is_some_and(|(_, t)| t.rem_euclid(180) == 90);
                        let (across, up) = if quarter {
                            (found.length, found.width)
                        } else {
                            (found.width, found.length)
                        };
                        (across, up, found.multiplier)
                    })
            }
            _ => None,
        };
        let sizes = match (sized(a), sized(b)) {
            (Some(one), Some(two)) if one != two => Some((one, two)),
            _ => None,
        };
        let size_words = sizes.map(|((w1, l1, m1), (w2, l2, m2))| {
            format!(
                "; their capacitors differ, {} by {} nm across and up, {m1} of them, against {} \
                 by {} nm, {m2}, so their rows can't be images",
                w1, l1, w2, l2
            )
        });
        let resistor_words = match (a, b) {
            (Native::Resistors(ra), Native::Resistors(rb)) => {
                let (na, nb) = (ra.names(), rb.names());
                if ra.tap == rb.tap {
                    let tap = ra.tap.str().unwrap_or("down");
                    let (upper, lower) = if image.a <= image.b {
                        (a.name(), b.name())
                    } else {
                        (b.name(), a.name())
                    };
                    let (other, inward, outward) = if tap == "down" {
                        ("up", lower, upper)
                    } else {
                        ("down", upper, lower)
                    };
                    Some(format!(
                        "; their taps both stand {tap}: write `tap = \"{other}\"` on {inward} \
                         (taps inward) or on {outward} (taps outward)"
                    ))
                } else if na.len() != nb.len() {
                    Some(format!(
                        "; {} draws {} {} and {} draws {}, so their rows can't be images",
                        a.name(),
                        na.len(),
                        if na.len() == 1 {
                            "resistor"
                        } else {
                            "resistors"
                        },
                        b.name(),
                        nb.len()
                    ))
                } else {
                    na.iter().enumerate().find_map(|(i, x)| {
                        let j = if image.across { nb.len() - 1 - i } else { i };
                        let y = &nb[j];
                        let (rx, ry) = (given.resistors.get(x)?, given.resistors.get(y)?);
                        let s1 = (&rx.cell, rx.width, rx.length, rx.multiplier);
                        let s2 = (&ry.cell, ry.width, ry.length, ry.multiplier);
                        (s1 != s2).then(|| {
                            format!(
                                "; {x} ({}, {} by {} nm, {} {}) and {y} ({}, {} by {} nm, {} {}) \
                                 differ, so their rows can't be images",
                                rx.cell,
                                rx.width,
                                rx.length,
                                rx.multiplier,
                                if rx.multiplier == 1 {
                                    "strip"
                                } else {
                                    "strips"
                                },
                                ry.cell,
                                ry.width,
                                ry.length,
                                ry.multiplier,
                                if ry.multiplier == 1 {
                                    "strip"
                                } else {
                                    "strips"
                                }
                            )
                        })
                    })
                }
            }
            _ => None,
        };
        let size_words = size_words.or(resistor_words);
        let hint = match (a, b, oriented) {
            _ if size_words.is_some() => "",
            (_, _, Some(true)) => {
                "; their contacts sides and turns are images and their capacitors alike, but \
                 their drawn shapes aren't: a plate's middle or an array of cuts may stand off \
                 the grid's points, as a size off the grid's step stands it, and reflect off \
                 the grid"
            }
            (_, _, Some(false)) => {
                "; of rows of a capacitor whose plates' middles and arrays of cuts reflect onto \
                 the grid, under mirror_y the image of one turned t states the same contacts \
                 side turned -t, or the other side turned 180 - t (one side unturned, or the \
                 other turned 180), and under a half_turn the other side turned t, or the same \
                 side turned t + 180"
            }
            (Native::CapacitorUnits(_), Native::CapacitorUnits(_), _) => {
                "; two rows of capacitor units are images where their legs leave on opposite \
                 sides and their units stand at mirrored places, alike in size, each turned as \
                 its image's turn mirrored, and their plates' middles and arrays of cuts \
                 reflect onto the grid"
            }
            (Native::Resistors(_), Native::Resistors(_), _) => {
                "; two rows of resistors are images where their taps stand on opposite sides and \
                 their resistors stand at mirrored places, alike in size and strip count, each \
                 pair both upright or both quarter-turned, with the mirrored terminals' nets \
                 deciding the angles"
            }
            _ => "",
        };
        let same = image.a == image.b;
        let (subject, other) = if same {
            (
                format!("{} is its own image", a.code()),
                "its own".to_string(),
            )
        } else {
            (
                format!("{} and {} are each other's images", a.code(), b.code()),
                format!("{}'s", b.name()),
            )
        };
        return refused(located(
            &source(a),
            &format!(
                "{subject} under a symmetry statement of their frame, but not as drawn on {}'s \
                 {} nm grid: {}'s conductors and cuts {how} aren't {other} on {}{}{hint}",
                given.tech.name(),
                given.tech.grid(),
                a.name(),
                differing.into_iter().collect::<Vec<_>>().join(", "),
                size_words.unwrap_or_default()
            ),
        ));
    }
    Ok(())
}

/// Checks each pair of transistor rows in `images` (`DeclaredFrame.images`,
/// emitted only for subcells claiming top-to-bottom transistor pair credit)
/// against their actual placed MOSFET geometry (`built_cells`, in bottom-up
/// order matching `cells.iter().rev()`): same MOSFET flavor (`kind`),
/// reflected placed shapes (`diff`, `poly`, contacts, metal, etc.), and
/// matching per-slot finger counts.
pub(super) fn check_transistor_images(
    given: &Given<'_>,
    rows: &[Native],
    images: &[RowImage],
    cells: &[&CellRow],
    built_cells: &[mos::Row],
    what: &str,
) -> Placing<()> {
    if images.is_empty() || built_cells.is_empty() {
        return Ok(());
    }
    let by_name: BTreeMap<String, &mos::Row> = cells
        .iter()
        .rev()
        .zip(built_cells.iter())
        .map(|(decl, built)| (cell_name(decl), built))
        .collect();
    let source = |row: &Native| row.source().map(str::to_string);
    for image in images {
        let (Some(a), Some(b)) = (rows.get(image.a), rows.get(image.b)) else {
            continue;
        };
        if !matches!(
            (a, b),
            (
                Native::Cell(CellRow::Transistors(_)),
                Native::Cell(CellRow::Transistors(_))
            )
        ) {
            continue;
        }
        let Some(&built_a) = by_name.get(&a.name()) else {
            continue;
        };
        let Some(&built_b) = by_name.get(&b.name()) else {
            continue;
        };
        if built_a.kind != built_b.kind {
            return refused(located(
                &source(a),
                &format!(
                    "{} and {}: a symmetry statement of {what} makes them each other's images, \
                     but {} draws {} and {} draws {}, so their rows can't be images",
                    a.code(),
                    b.code(),
                    a.name(),
                    built_a.kind,
                    b.name(),
                    built_b.kind
                ),
            ));
        }
        let shapes_of = |row: &mos::Row| -> Placing<(Vec<(String, Rect)>, Rect)> {
            let shapes: Vec<(String, Rect)> = row
                .shapes
                .iter()
                .map(|s| (s.layer.clone(), s.rect))
                .collect();
            let bound = devices::bounding(shapes.iter().map(|(_, r)| *r))?;
            Ok((shapes, bound))
        };
        let (upper, over) = shapes_of(built_a)?;
        let (lower, under) = shapes_of(built_b)?;
        let turned: BTreeSet<(String, Rect)> = upper
            .iter()
            .map(|(layer, r)| {
                let (y0, y1) = (over.y1 - r.y1, over.y1 - r.y0);
                let (x0, x1) = if image.across {
                    (-r.x1, -r.x0)
                } else {
                    (r.x0, r.x1)
                };
                Ok((layer.clone(), Rect::checked(x0, y0, x1, y1)?))
            })
            .collect::<std::result::Result<_, geometry::Empty>>()?;
        let drawn: BTreeSet<(String, Rect)> = lower
            .iter()
            .map(|(layer, r)| {
                Ok((
                    layer.clone(),
                    Rect::checked(r.x0, r.y0 - under.y0, r.x1, r.y1 - under.y0)?,
                ))
            })
            .collect::<std::result::Result<_, geometry::Empty>>()?;
        let how = if image.across {
            "turned top to bottom and across the axis"
        } else {
            "turned top to bottom"
        };
        if turned != drawn {
            let differing: BTreeSet<&str> = turned
                .symmetric_difference(&drawn)
                .map(|(layer, _)| layer.as_str())
                .collect();
            return refused(located(
                &source(a),
                &format!(
                    "{} and {} are each other's images under a symmetry statement of their frame, \
                     but not as drawn on {}'s {} nm grid: {}'s conductors and cuts {how} aren't \
                     {}'s on {}; two rows of transistors are images where their `sd` sides are \
                     opposite and their devices, finger counts, diffusion sharing, dummies and \
                     contacts reflect onto each other",
                    a.code(),
                    b.code(),
                    given.tech.name(),
                    given.tech.grid(),
                    a.name(),
                    b.name(),
                    differing.into_iter().collect::<Vec<_>>().join(", "),
                ),
            ));
        }
        let fa: Vec<i64> = built_a.fingers.iter().map(|(_, n)| *n).collect();
        let mut fb: Vec<i64> = built_b.fingers.iter().map(|(_, n)| *n).collect();
        if image.across {
            fb.reverse();
        }
        if fa != fb {
            return refused(located(
                &source(a),
                &format!(
                    "{} and {} are each other's images under a symmetry statement of their frame, \
                     but their drawn finger counts differ ({fa:?} against {fb:?}), so their rows \
                     can't be images",
                    a.code(),
                    b.code(),
                ),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;
