// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows that a symmetry statement of a frame makes each other's images,
//! held to be mirror images as drawn.

use std::collections::{BTreeMap, BTreeSet};

use devices::passives::Drawing;
use devices::{Rect, mos};

use super::{Given, Native, Placing, cell_name, refused};
use crate::declarations::{CellRow, RowImage, located};

/// Two rows of a frame that a symmetry statement of it makes each other's
/// images, `a` the first that its `image` gives, whose source and code its
/// refusals follow.
struct ImagePair<'r> {
    image: &'r RowImage,
    a: &'r Native,
    b: &'r Native,
}

/// A row's shapes as its image's are compared with them, each its layer and
/// its box.
type Shapes = Vec<(String, Rect)>;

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
        let pair = ImagePair { image, a, b };
        pair.check_declared(given, what)?;
        // Rows of transistors are checked on the placed MOSFET geometry
        // (`check_transistor_images`) once `drawn_rows` has drawn it.
        if !matches!(a, Native::Cell(_)) {
            pair.check_drawn(given, drawings)?;
        }
    }
    Ok(())
}

/// `row`'s shapes of its drawing among `drawings` that have a net (plus the
/// resistor body layer for a row of resistors), by layer and box.
fn netted(given: &Given<'_>, row: &Native, drawings: &[(String, Drawing)]) -> Shapes {
    let name = row.name();
    let drawing = drawings
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, d)| d)
        .expect("a passive row's drawing");
    let body = body_layer(given, row);
    drawing
        .shapes
        .iter()
        .filter(|s| !s.net.is_empty() || body == Some(s.layer.as_str()))
        .map(|s| (s.layer.clone(), s.rect))
        .collect()
}

/// The layer of the bodies of `row`'s resistors; None of any other row.
fn body_layer<'g>(given: &Given<'g>, row: &Native) -> Option<&'g str> {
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
}

/// The layers on which `lower`, a row's shapes, aren't the image of
/// `upper`'s: these turned top to bottom about the middle of their box, and
/// across x about the axis, x = 0, where `across`, each row's box taken where
/// it stands top to bottom. None where the two are images.
fn differing_layers(upper: &Shapes, lower: &Shapes, across: bool) -> Placing<BTreeSet<String>> {
    let over = devices::bounding(upper.iter().map(|(_, r)| *r))?;
    let under = devices::bounding(lower.iter().map(|(_, r)| *r))?;
    let turned: BTreeSet<(String, Rect)> = upper
        .iter()
        .map(|(layer, r)| {
            let (y0, y1) = (over.y1 - r.y1, over.y1 - r.y0);
            let (x0, x1) = if across { (-r.x1, -r.x0) } else { (r.x0, r.x1) };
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
    Ok(turned
        .symmetric_difference(&drawn)
        .map(|(layer, _)| layer.clone())
        .collect())
}

impl ImagePair<'_> {
    /// How the statement turns the one row into the other.
    fn turned_words(&self) -> &'static str {
        if self.image.across {
            "turned top to bottom and across the axis"
        } else {
            "turned top to bottom"
        }
    }

    /// Refuse the pair in `words`, after its first row's source.
    fn refuse<T>(&self, words: &str) -> Placing<T> {
        refused(located(&self.a.source().map(str::to_string), words))
    }

    /// Refuse the pair as declared: two rows that aren't alike, a row that
    /// can't be its own image, or rows of two cells of resistors.
    fn check_declared(&self, given: &Given<'_>, what: &str) -> Placing<()> {
        let ImagePair { image, a, b } = *self;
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
            return self.refuse(&format!(
                "{} and {}: {what}'s rows are made each other's images by a symmetry \
                 statement only where both are rows of a capacitor or of capacitor units, \
                 both are rows of resistors, or both are rows of transistors",
                a.code(),
                b.code()
            ));
        }
        if let Native::Cell(CellRow::Transistors(ta)) = a
            && image.a == image.b
        {
            return self.refuse(&format!(
                "{} is its own image under a symmetry statement of its frame, but a row \
                 of transistors' sources and drains stand on one side ({}), so it can't \
                 be its own top-to-bottom image",
                a.code(),
                ta.sd.str().unwrap_or("up")
            ));
        }
        if image.a == image.b
            && let Native::Resistors(r) = a
        {
            return self.refuse(&format!(
                "{} is its own image under a symmetry statement of its frame, but a row of \
                 resistors' tap stands on one side ({}), so it can't be its own \
                 top-to-bottom image",
                a.code(),
                r.tap.str().unwrap_or("down")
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
            return self.refuse(&format!(
                "{} and {}: a symmetry statement of {} makes them each other's images, \
                 but {} draws {} and {} draws {}, so their rows can't be images",
                a.code(),
                b.code(),
                what,
                a.name(),
                fa.cell,
                b.name(),
                fb.cell
            ));
        }
        Ok(())
    }

    /// Refuse the pair of passive rows where they aren't images as drawn, of
    /// `drawings`, saying on which layers they differ, and what of their
    /// declarations differs, or how two such rows are images.
    fn check_drawn(&self, given: &Given<'_>, drawings: &[(String, Drawing)]) -> Placing<()> {
        let ImagePair { image, a, b } = *self;
        let differing = differing_layers(
            &netted(given, a, drawings),
            &netted(given, b, drawings),
            image.across,
        )?;
        if differing.is_empty() {
            return Ok(());
        }
        let mismatch = self
            .capacitor_mismatch(given)
            .or_else(|| self.resistor_mismatch(given));
        let hint = if mismatch.is_some() { "" } else { self.hint() };
        let (subject, other) = if image.a == image.b {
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
        self.refuse(&format!(
            "{subject} under a symmetry statement of their frame, but not as drawn on {}'s \
             {} nm grid: {}'s conductors and cuts {} aren't {other} on {}{}{hint}",
            given.tech.name(),
            given.tech.grid(),
            a.name(),
            self.turned_words(),
            differing.into_iter().collect::<Vec<_>>().join(", "),
            mismatch.unwrap_or_default()
        ))
    }

    /// Of two rows of a capacitor, whether their sides and turns are
    /// images: a drawing that is its own image top to bottom in its
    /// netted shapes, turned t, has as image under mirror_y the same
    /// side turned -t, or the other side turned 180 - t, and under a
    /// half_turn the other side turned t, or the same side turned
    /// t + 180.
    fn oriented(&self) -> Option<bool> {
        let orientation = |row: &Native| match row {
            Native::Capacitors(c) => Some((
                c.contacts.str().unwrap_or_default().to_string(),
                c.turned.first().map_or(0, |(_, t)| t.rem_euclid(360)),
            )),
            _ => None,
        };
        let flipped = |side: &str| if side == "left" { "right" } else { "left" };
        match (orientation(self.a), orientation(self.b)) {
            (Some((side, turn)), Some(found)) => {
                let images = if self.image.across {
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
        }
    }

    /// Of two rows of a capacitor, the words of their capacitors' sizes and
    /// multipliers where they differ, which they do before any orientation
    /// does.
    fn capacitor_mismatch(&self, given: &Given<'_>) -> Option<String> {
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
        let sizes = match (sized(self.a), sized(self.b)) {
            (Some(one), Some(two)) if one != two => Some((one, two)),
            _ => None,
        };
        sizes.map(|((w1, l1, m1), (w2, l2, m2))| {
            format!(
                "; their capacitors differ, {} by {} nm across and up, {m1} of them, against {} \
                 by {} nm, {m2}, so their rows can't be images",
                w1, l1, w2, l2
            )
        })
    }

    /// Of two rows of resistors, the words of the first of these that keeps
    /// them from being images: their taps on one side, their numbers of
    /// resistors, or two resistors at mirrored places that differ in size.
    fn resistor_mismatch(&self, given: &Given<'_>) -> Option<String> {
        let (Native::Resistors(ra), Native::Resistors(rb)) = (self.a, self.b) else {
            return None;
        };
        let (na, nb) = (ra.names(), rb.names());
        if ra.tap == rb.tap {
            let tap = ra.tap.str().unwrap_or("down");
            let (upper, lower) = if self.image.a <= self.image.b {
                (self.a.name(), self.b.name())
            } else {
                (self.b.name(), self.a.name())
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
                self.a.name(),
                na.len(),
                if na.len() == 1 {
                    "resistor"
                } else {
                    "resistors"
                },
                self.b.name(),
                nb.len()
            ))
        } else {
            na.iter().enumerate().find_map(|(i, x)| {
                let j = if self.image.across {
                    nb.len() - 1 - i
                } else {
                    i
                };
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

    /// How two rows of the pair's kind are images, of rows whose
    /// declarations alone don't say why they aren't.
    fn hint(&self) -> &'static str {
        match (self.a, self.b, self.oriented()) {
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
        }
    }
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
        let (Some(built_a), Some(built_b)) = (by_name.get(&a.name()), by_name.get(&b.name()))
        else {
            continue;
        };
        ImagePair { image, a, b }.check_transistors(given, built_a, built_b, what)?;
    }
    Ok(())
}

impl ImagePair<'_> {
    /// Refuse the pair of rows of transistors where they aren't images as
    /// placed, `built_a` and `built_b`: of two kinds, of shapes that differ
    /// from their images, or of other finger counts at mirrored places.
    fn check_transistors(
        &self,
        given: &Given<'_>,
        built_a: &mos::Row,
        built_b: &mos::Row,
        what: &str,
    ) -> Placing<()> {
        let ImagePair { image, a, b } = *self;
        if built_a.kind != built_b.kind {
            return self.refuse(&format!(
                "{} and {}: a symmetry statement of {what} makes them each other's images, \
                 but {} draws {} and {} draws {}, so their rows can't be images",
                a.code(),
                b.code(),
                a.name(),
                built_a.kind,
                b.name(),
                built_b.kind
            ));
        }
        let shapes_of = |row: &mos::Row| -> Shapes {
            (row.shapes.iter())
                .map(|s| (s.layer.clone(), s.rect))
                .collect()
        };
        let differing = differing_layers(&shapes_of(built_a), &shapes_of(built_b), image.across)?;
        if !differing.is_empty() {
            return self.refuse(&format!(
                "{} and {} are each other's images under a symmetry statement of their frame, \
                 but not as drawn on {}'s {} nm grid: {}'s conductors and cuts {} aren't \
                 {}'s on {}; two rows of transistors are images where their `sd` sides are \
                 opposite and their devices, finger counts, diffusion sharing, dummies and \
                 contacts reflect onto each other",
                a.code(),
                b.code(),
                given.tech.name(),
                given.tech.grid(),
                a.name(),
                self.turned_words(),
                b.name(),
                differing.into_iter().collect::<Vec<_>>().join(", "),
            ));
        }
        let fa: Vec<i64> = built_a.fingers.iter().map(|(_, n)| *n).collect();
        let mut fb: Vec<i64> = built_b.fingers.iter().map(|(_, n)| *n).collect();
        if image.across {
            fb.reverse();
        }
        if fa != fb {
            return self.refuse(&format!(
                "{} and {} are each other's images under a symmetry statement of their frame, \
                 but their drawn finger counts differ ({fa:?} against {fb:?}), so their rows \
                 can't be images",
                a.code(),
                b.code(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;
