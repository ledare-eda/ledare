// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `finish`'s checks of the techniques, the abutment, the intervening rows
//! and the subcells' partial statements, each `_Finishing`'s step: the
//! crates' views (`techniques`, `margins`, `intervening_rows`) built of the
//! program's state as the extension built them of the Python's. The
//! program's names are always text, so a check reads every name that the
//! Python's binding read as text, and a shape's identity, which the
//! Python's `is` read, is its place.

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;

use draw_inputs::Failure;
use draw_rows::Object;
use geometry::{Rect, Side};
use placement_rust_proto::ledare::rows::{DeclaredRow, declared_row};
use statements::Stated;
use techniques::stated_metal::{Asked, Metal, Own, Part};

use crate::cells::{self, Flat};
use crate::checks::{RowsView, Stack, raised_in, rules_stop, spacing_shapes};
use crate::{Finishing, Stop, intents, um};

/// A shape as the stated metal's checks read it, its names read.
pub(crate) fn metal(s: &Flat) -> Metal<'_> {
    Metal {
        layer: &s.layer,
        rect: s.rect,
        net: &s.net,
        relaxed_strip: s.relaxed_strip,
        layer_read: true,
        net_read: true,
    }
}

/// A row's declaration, of transistors or taps, as the rows' crate holds
/// it, None of another row.
fn cell_row(row: &DeclaredRow) -> Option<rows::declarations::CellRow> {
    match rows::messages::native_of(row) {
        rows::native::Native::Cell(cell) => Some(cell),
        _ => None,
    }
}

/// `names` borrowed.
fn names(names: &[String]) -> Vec<&str> {
    names.iter().map(String::as_str).collect()
}

/// A declared value as the Python's row held it: an int.
pub(crate) fn int_of(value: &rows::text::Value) -> i64 {
    match value {
        rows::text::Value::Int(n) => *n,
        rows::text::Value::Bool(b) => i64::from(*b),
        _ => 0,
    }
}

/// A declared value as the Python's row held it: a bool.
pub(crate) fn bool_of(value: &rows::text::Value) -> bool {
    match value {
        rows::text::Value::Bool(b) => *b,
        rows::text::Value::Int(n) => *n != 0,
        _ => false,
    }
}

/// The shapes that may reach a side, each its layer, rectangle and net.
pub(crate) type Reaching = Vec<(String, Rect, String)>;

/// The sides of an abutting cell, in the order that abutment.py read them.
const SIDES: [(&str, Side); 4] = [
    ("top", Side::Top),
    ("bottom", Side::Bottom),
    ("left", Side::Left),
    ("right", Side::Right),
];

/// `rect`'s extent along an edge on `side` (as abutment.py's `_along` was).
pub(crate) fn along(rect: &Rect, side: Side) -> (i64, i64) {
    match side {
        Side::Top | Side::Bottom => (rect.x0, rect.x1),
        Side::Left | Side::Right => (rect.y0, rect.y1),
    }
}

/// A length in nm, past 64 bits too, in um as Python's `f"{nm / 1000:g}"`.
pub(crate) fn um_wide(nm: i128) -> String {
    match i64::try_from(nm) {
        Ok(nm) => um(nm),
        Err(_) => python_format::format_g(nm as f64 / 1000.0),
    }
}

/// A drawing's failure in the layout `name`, a devices crate's, as the
/// Python's raised it: the rules' (`rules_stop`); a row's mos.py's MosError
/// and a passive's passives.py's PassivesError, of their classes; and an
/// emptied rectangle or a value of none, the extension's ValueError.
pub(crate) fn devices_stop(name: &str, failure: devices::Error) -> Stop {
    match failure {
        devices::Error::Tech(error) => rules_stop(name, error),
        devices::Error::Mos(words) => Stop::RaisedAs("MosError", words),
        devices::Error::Passives(words) => Stop::RaisedAs("PassivesError", words),
        devices::Error::Key(key) => raised_in(name, "KeyError", &ledare_literals::quoted(&key)),
        devices::Error::KeyInt(key) => raised_in(name, "KeyError", &key.to_string()),
        devices::Error::Index(words) => raised_in(name, "IndexError", &words),
        other @ (devices::Error::Empty(_) | devices::Error::Value(_)) => {
            Stop::RaisedAs("ValueError", other.to_string())
        }
    }
}

/// A techniques check's refusal in the layout `name` as the Python raised
/// it: an emptied rectangle, a value of none and an empty sequence's
/// `min`, a ValueError of its own; a drawing's (`devices_stop`).
pub(crate) fn techniques_stop(name: &str, refusal: techniques::Refusal<Stop>) -> Stop {
    use techniques::Refusal as R;
    match refusal {
        R::Empty(empty) => Stop::RaisedAs("ValueError", empty.to_string()),
        R::Index(words) => raised_in(name, "IndexError", words),
        R::Raised(stop) => stop,
        R::Value(words) => Stop::RaisedAs("ValueError", words),
        R::Overflow => raised_in(
            name,
            "OverflowError",
            "a coordinate past the 64 bits that a Rect or a Transform holds",
        ),
        R::Drawn(failure) => devices_stop(name, failure),
        R::UnreadableLayer(_) | R::UnreadableNet(_) => raised_in(
            name,
            "RuntimeError",
            "an unreadable name of a check that reads no names",
        ),
        R::Key(key) => raised_in(name, "KeyError", &ledare_literals::quoted(&key)),
        R::Arithmetic(failure) => {
            let words = failure.to_string();
            match failure {
                statements::Arithmetic::ZeroDivision => {
                    raised_in(name, "ZeroDivisionError", &words)
                }
                statements::Arithmetic::Overflow(_) => raised_in(name, "OverflowError", &words),
                statements::Arithmetic::Empty => Stop::RaisedAs("ValueError", words),
            }
        }
    }
}

impl Finishing<'_, '_> {
    /// The check `step` of the techniques and the rest.
    pub(crate) fn technique(&mut self, step: &str) -> Result<Vec<String>, Stop> {
        match step {
            "intervening" => self.intervening(),
            "abutment" => self.abutment(),
            "rows_techniques" => self.rows_techniques(),
            "stated_techniques" => self.stated_techniques(),
            "spaced" => self.spaced(),
            "widened" => self.widened(),
            "covered" => self.covered(),
            "unstated_partials" => self.unstated_partials(),
            "dummy_switches" => self.dummy_switches(),
            other => Err(Stop::Failed(Failure::Unread(format!(
                "no step of finish's is named {other}"
            )))),
        }
    }

    /// A drawing's failure, a devices crate's, as the Python's raised it
    /// (`devices_stop`).
    pub(crate) fn devices_failed(&self, failure: devices::Error) -> Stop {
        devices_stop(&self.name, failure)
    }

    /// A techniques check's refusal as the Python raised it
    /// (`techniques_stop`).
    pub(crate) fn techniques_refused(&self, refusal: techniques::Refusal<Stop>) -> Stop {
        techniques_stop(&self.name, refusal)
    }

    /// The name of the row whose diffusion holds `rect` (`_row_of`): of the
    /// cell's own rows, not a row of cells that places a subcell; "".
    fn row_of(&self, view: Option<&RowsView>, rect: &Rect) -> Result<String, Stop> {
        let Some(view) = view else {
            return Ok(String::new());
        };
        let mut subcells: HashSet<String> = HashSet::new();
        for held in &self.drawing.rows.subcells {
            let subcell = held
                .decoded()
                .map_err(|error| Failure::Unread(format!("the subcells: {error}")))?;
            if let Some(part) = subcell.part.as_option() {
                subcells.insert(part.name.clone());
            }
        }
        for row in &view.rows {
            if row.placements.iter().any(|p| subcells.contains(p)) {
                continue;
            }
            if row.active.contains(rect) {
                return Ok(row.name.clone());
            }
        }
        Ok(String::new())
    }

    /// Every channel near a large marker without a row between them
    /// (`intervening_rows::unprotected`), on the cell's flat shapes.
    fn intervening(&self) -> Result<Vec<String>, Stop> {
        let flat = self.flat()?;
        let rules = self.rules();
        let figures = rules
            .intervening_rows
            .as_option()
            .cloned()
            .unwrap_or_default();
        let given = intervening_rows::Figures {
            markers: figures
                .markers
                .iter()
                .map(|m| intervening_rows::MarkerLayer {
                    layer: &m.layer,
                    rule: &m.rule,
                })
                .collect(),
            marker_side_nm: figures.marker_side_nm,
            reach_nm: figures.reach_nm,
            gap_nm: figures.gap_nm,
        };
        let shapes: Vec<intervening_rows::Shape<'_>> = flat
            .iter()
            .map(|s| intervening_rows::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let view = RowsView::of(self)?;
        intervening_rows::unprotected(&self.name, &shapes, &given, |rect| {
            self.row_of(view.as_ref(), &rect)
        })
        .map_err(|refusal| match refusal {
            intervening_rows::Refusal::UnknownSide(side) => {
                self.raised("KeyError", &ledare_literals::quoted(&side))
            }
            intervening_rows::Refusal::Edge(value) => self.raised(
                "OverflowError",
                &format!("{value}: an edge past the 64 bits that a Rect holds"),
            ),
            intervening_rows::Refusal::Named(stop) => stop,
        })
    }

    /// The rows' figures that the statements keep at the PDK's least
    /// (`Tech.least_rows`, which `state` widens).
    pub(crate) fn least_rows(&self) -> tech::LeastRows {
        let stated: Vec<Stated> = self.stated().cloned().collect();
        let names = rows_inputs::least_rows(&stated);
        tech::LeastRows::of(names.iter().map(String::as_str))
    }

    /// The shapes that may reach each side, in the order of the sides
    /// (`SIDES`): the wires that the routing ended
    /// there to meet a neighbour's, then the pins of the ports that the
    /// schematic joins at an edge, each its layer, rectangle and net.
    pub(crate) fn edge_shapes(&self) -> Result<Vec<(Side, Reaching)>, Stop> {
        let allowed = self.allowed_shapes()?;
        Ok(SIDES
            .iter()
            .zip(allowed)
            .map(|((_, side), shapes)| (*side, shapes))
            .collect())
    }

    /// The shapes that may reach each side, by the sides' places in `SIDES`.
    fn allowed_shapes(&self) -> Result<Vec<Reaching>, Stop> {
        let edges: HashMap<String, &'static str> = self.edges().into_iter().collect();
        let mut allowed: Vec<Reaching> = vec![Vec::new(); 4];
        let at = |word: &str| SIDES.iter().position(|(w, _)| *w == word);
        for object in &self.drawing.own.meeting {
            let Object::Lowered(bytes) = object else {
                continue;
            };
            let meeting =
                build_decode::decode::<lowering_rust_proto::ledare::lowering::Meeting>(bytes)
                    .map_err(|error| Failure::Unread(format!("a meeting wire: {error}")))?;
            let side = match meeting.side.as_known() {
                Some(circuit_rust_proto::ledare::port::Edge::TOP) => "top",
                Some(circuit_rust_proto::ledare::port::Edge::BOTTOM) => "bottom",
                Some(circuit_rust_proto::ledare::port::Edge::LEFT) => "left",
                Some(circuit_rust_proto::ledare::port::Edge::RIGHT) => "right",
                _ => continue,
            };
            if let (Some(k), Some(shape)) = (at(side), meeting.shape.as_option()) {
                allowed[k].push((
                    shape.layer.clone(),
                    cell_tree::rect(shape.rect.as_option()),
                    shape.net.clone(),
                ));
            }
        }
        for pin in &self.drawing.cell.pins {
            if let Some(k) = edges.get(&pin.net).and_then(|w| at(w)) {
                allowed[k].push((
                    pin.layer.clone(),
                    cell_tree::rect(pin.rect.as_option()),
                    pin.net.clone(),
                ));
            }
        }
        Ok(allowed)
    }

    /// Builds the checked abutting-edge exemption policy (offered mating ends
    /// with recovered backing conductors for forwarded child/subcell sites,
    /// plus BFS-connected unexported local meeting wires) when this cell has
    /// an explicit checked interface; returns `Ok(None)` for legacy layouts.
    pub(crate) fn checked_eligible_abutment(
        &self,
    ) -> Result<Option<relaxed_room::CheckedAbutment>, Stop> {
        let Some(policy) = self.checked_abutment.as_ref() else {
            return Ok(None);
        };
        let mut by_side: [Vec<relaxed_room::EligibleEnd>; 4] = Default::default();
        let side_idx = |side: Side| match side {
            Side::Top => 0,
            Side::Bottom => 1,
            Side::Left => 2,
            Side::Right => 3,
        };
        let wanted_instances: HashSet<&str> = policy
            .sides
            .iter()
            .flat_map(|(_, ends)| ends)
            .flat_map(|e| e.forwarded_instances.iter().map(String::as_str))
            .collect();
        let forwarded_shapes = if wanted_instances.is_empty() {
            HashMap::new()
        } else {
            let blocks = cells::blocks_of(&self.inputs.package);
            cells::flattened_instances(&self.placed, &wanted_instances, self.module, &blocks)
                .map_err(|u| self.unwalked(u))?
        };
        for (side, ends) in &policy.sides {
            for end in ends {
                let mut resolved = end.clone();
                if !resolved.forwarded_instances.is_empty() {
                    let candidates: Vec<Rect> = resolved
                        .forwarded_instances
                        .iter()
                        .filter_map(|inst| forwarded_shapes.get(inst))
                        .flatten()
                        .filter(|s| {
                            !s.relaxed_strip && s.layer == resolved.layer && s.net == resolved.net
                        })
                        .map(|s| s.rect)
                        .collect();
                    resolved.collect_in_span_contributors(*side, candidates);
                }
                by_side[side_idx(*side)].push(resolved);
            }
        }
        // Preserve the existing local exception for explicit unexported local
        // meeting wires (e.g. unexported tap rails continuing to the edge),
        // strictly excluding exported runs, parts, and continued exported rails.
        let own_pre_relax: Vec<(String, Rect, String)> = self
            .drawing
            .cell
            .shapes
            .iter()
            .filter(|s| !s.relaxed_strip)
            .map(|s| {
                (
                    s.layer.clone(),
                    cell_tree::rect(s.rect.as_option()),
                    s.net.clone(),
                )
            })
            .collect();
        for object in &self.drawing.own.meeting {
            let Object::Lowered(bytes) = object else {
                continue;
            };
            let meeting =
                build_decode::decode::<lowering_rust_proto::ledare::lowering::Meeting>(bytes)
                    .map_err(|error| Failure::Unread(format!("a meeting wire: {error}")))?;
            if !meeting.unexported {
                continue;
            }
            let side = match meeting.side.as_known() {
                Some(circuit_rust_proto::ledare::port::Edge::TOP) => Side::Top,
                Some(circuit_rust_proto::ledare::port::Edge::BOTTOM) => Side::Bottom,
                Some(circuit_rust_proto::ledare::port::Edge::LEFT) => Side::Left,
                Some(circuit_rust_proto::ledare::port::Edge::RIGHT) => Side::Right,
                _ => continue,
            };
            let Some(shape) = meeting.shape.as_option() else {
                continue;
            };
            let wire_rect = cell_tree::rect(shape.rect.as_option());
            // Collect all pre-finishing cell-0 shapes on `(layer, net)` that
            // fit strictly within this unexported wire's transverse span and
            // edge-connect to it (e.g. the native tap rail body behind its
            // left/right continuation segments).
            let mut end = relaxed_room::EligibleEnd {
                layer: shape.layer.clone(),
                net: shape.net.clone(),
                strip: wire_rect,
                contributors: vec![wire_rect],
                forwarded_instances: Vec::new(),
            };
            end.collect_in_span_contributors(
                side,
                own_pre_relax
                    .iter()
                    .filter(|(layer, _, net)| *layer == shape.layer && *net == shape.net)
                    .map(|(_, rect, _)| *rect),
            );
            by_side[side_idx(side)].push(end);
        }
        let sides = SIDES
            .iter()
            .zip(by_side)
            .map(|((_, side), ends)| (*side, ends))
            .collect();
        Ok(Some(relaxed_room::CheckedAbutment { sides }))
    }

    /// The shapes of the abutting cell nearer an edge where it abuts than
    /// their margins (the crate `margins`), but those allowed there.
    fn abutment(&self) -> Result<Vec<String>, Stop> {
        let checked_policy = self.checked_eligible_abutment()?;
        let allowed = if checked_policy.is_none() {
            self.allowed_shapes()?
        } else {
            Vec::new()
        };
        let flat = self.flat()?;
        let shapes = spacing_shapes(&flat);
        let kept = margins::margins(&self.inputs.tech, &shapes, self.least_rows())
            .map_err(|e| self.rules_failed(e))?;
        let bbox = self.bbox()?;
        let abutting: Vec<&str> = self.drawing.own.abutting.iter().map(|e| e.name()).collect();
        let mut problems = Vec::new();
        for (k, (word, side)) in SIDES.iter().enumerate() {
            if !abutting.contains(word) {
                continue;
            }
            let edge = bbox.reach(*side);
            let meeting: Vec<&(String, Rect, String)> = if checked_policy.is_none() {
                allowed[k]
                    .iter()
                    .filter(|(_, r, _)| r.reach(*side) == edge)
                    .collect()
            } else {
                Vec::new()
            };
            for (shape, &keep) in flat.iter().zip(&kept) {
                if keep == 0 {
                    continue;
                }
                let distance = (i128::from(edge) - i128::from(shape.rect.reach(*side))).abs();
                if distance >= i128::from(keep) {
                    continue;
                }
                if let Some(checked) = checked_policy.as_ref() {
                    let allowed_here = if !shape.relaxed_strip {
                        checked.allows_pre_finishing(
                            *side,
                            edge,
                            &shape.layer,
                            &shape.net,
                            &shape.rect,
                        )
                    } else if let Some(origins) = self.relaxed_origins.get(&(
                        shape.layer.clone(),
                        shape.rect,
                        shape.net.clone(),
                    )) {
                        origins.iter().any(|origin| {
                            checked.allows_addition(
                                *side,
                                edge,
                                &shape.layer,
                                &shape.net,
                                origin,
                                &shape.rect,
                            )
                        })
                    } else {
                        checked.allows_attached(*side, edge, &shape.layer, &shape.net, &shape.rect)
                    };
                    if allowed_here {
                        continue;
                    }
                    let net = if shape.net.is_empty() {
                        String::new()
                    } else {
                        format!(", {}", shape.net)
                    };
                    problems.push(format!(
                        "{} {}{net} is {} um from the cell's {word} edge, where the cell abuts \
                         its neighbours (`abut`): it keeps {} um, half its layer's spacing or \
                         what it needs beyond the half that a neighbour's shape keeps, unless \
                         the conductor has an offered mating end (`reaches` or `continuable`) on \
                         the {word} edge or is an unexported local meeting wire",
                        shape.layer,
                        shape.rect,
                        um_wide(distance),
                        um(keep)
                    ));
                    continue;
                }
                let (lo, hi) = along(&shape.rect, *side);
                if meeting.iter().any(|(layer, r, net)| {
                    *layer == shape.layer
                        && *net == shape.net
                        && along(r, *side).0 <= lo
                        && hi <= along(r, *side).1
                }) {
                    continue;
                }
                let net = if shape.net.is_empty() {
                    String::new()
                } else {
                    format!(", {}", shape.net)
                };
                problems.push(format!(
                    "{} {}{net} is {} um from the cell's {word} edge, where the cell abuts its \
                     neighbours (Layout.abut): it keeps {} um, half its layer's spacing or what \
                     it needs beyond the half that a neighbour's shape keeps, unless the routing \
                     ends it at that edge as a pin or a rail, or it is the pin of a port that \
                     the schematic joins there",
                    shape.layer,
                    shape.rect,
                    um_wide(distance),
                    um(keep)
                ));
            }
        }
        Ok(problems)
    }

    /// The rows of transistors and taps, as the techniques' checks read
    /// them: each row's declaration of transistors, None of taps, and its
    /// words, its own `repr`.
    fn technique_rows(
        &self,
        declared: &[&DeclaredRow],
    ) -> Vec<(Option<rows::declarations::Transistors>, String)> {
        declared
            .iter()
            .map(|row| {
                let cell = cell_row(row);
                let words = cell.as_ref().map(|c| c.code()).unwrap_or_default();
                let transistors = match cell {
                    Some(rows::declarations::CellRow::Transistors(t)) => Some(t),
                    _ => None,
                };
                (transistors, words)
            })
            .collect()
    }

    /// The rows' techniques: their guard rings, and of each frame's rows of
    /// transistors and taps, their dummies, the marks between neighbours
    /// and their butted taps (`rows_techniques`); the stacks that the
    /// stated techniques read.
    fn rows_techniques(&mut self) -> Result<Vec<String>, Stop> {
        let Some(view) = RowsView::of(self)? else {
            return Ok(Vec::new());
        };
        let passive_rows: HashSet<&str> = view
            .rows
            .iter()
            .filter(|r| {
                matches!(
                    r.declaration.as_ref().and_then(|d| d.row.as_ref()),
                    Some(
                        declared_row::Row::Resistors(_)
                            | declared_row::Row::Capacitors(_)
                            | declared_row::Row::CapacitorUnits(_)
                            | declared_row::Row::Diodes(_)
                    )
                )
            })
            .map(|r| r.name.as_str())
            .collect();
        let passive: HashSet<(&str, Rect, &str)> = view
            .owners
            .iter()
            .filter(|(_, owner)| passive_rows.contains(owner.as_str()))
            .map(|(k, _)| {
                let (layer, rect, net) = &view.shapes[*k];
                (layer.as_str(), *rect, net.as_str())
            })
            .collect();
        let own = self.own_shapes();
        // A shape is a passive row's where it equals one, as a `Shape`
        // compares: its layer, rectangle and net, and no relaxed strip.
        let kept: Vec<Flat> = own
            .into_iter()
            .filter(|s| {
                s.relaxed_strip || !passive.contains(&(s.layer.as_str(), s.rect, s.net.as_str()))
            })
            .collect();
        let mut problems = self.unringed(&view, &kept)?;
        // The rows' guard rings' columns' shapes, left out.
        let mut columns: Vec<(String, Rect)> = Vec::new();
        for g in &view.placed.rings {
            for &k in &g.shapes {
                let (layer, rect, _) = usize::try_from(k)
                    .ok()
                    .and_then(|k| view.shapes.get(k))
                    .ok_or_else(|| self.raised("IndexError", "tuple index out of range"))?;
                columns.push((layer.clone(), *rect));
            }
        }
        let shapes: Vec<Flat> = if columns.is_empty() {
            kept
        } else {
            let rects: Vec<Rect> = kept.iter().map(|s| s.rect).collect();
            let at = techniques::rings::without_columns(&rects, &columns, |i| {
                Ok::<String, Infallible>(kept[i].layer.clone())
            })
            .unwrap_or_else(|never| match never {});
            at.into_iter().map(|i| kept[i].clone()).collect()
        };
        let mut stacks = Vec::new();
        let frames: Vec<Option<&(String, Rect, usize, usize)>> = if view.frames.is_empty() {
            vec![None]
        } else {
            view.frames.iter().map(Some).collect()
        };
        for (frame_index, placed) in frames.into_iter().enumerate() {
            let own: Option<HashSet<(&str, Rect)>> = placed.map(|(_, _, start, end)| {
                view.shapes[*start..*end]
                    .iter()
                    .map(|(l, r, _)| (l.as_str(), *r))
                    .collect()
            });
            let rows: Vec<&crate::checks::RowView> = view
                .rows
                .iter()
                .filter(|r| placed.is_none_or(|(name, ..)| r.frame == *name))
                .collect();
            let mut names = Vec::new();
            let mut indices = Vec::new();
            for (k, r) in rows.iter().enumerate() {
                if r.declaration.as_ref().and_then(cell_row).is_some() {
                    names.push(r.name.clone());
                    indices.push(k);
                }
            }
            if placed.is_none() && view.shapes.is_empty() {
                continue;
            }
            let bbox = match placed {
                Some((_, envelope, _, _)) => *envelope,
                None => {
                    Rect::bounding(view.shapes.iter().map(|(_, r, _)| *r)).ok_or_else(|| {
                        Stop::RaisedAs("ValueError", "no rectangles to bound".to_string())
                    })?
                }
            };
            stacks.push(Stack {
                rows: names,
                shapes: match &own {
                    None => shapes.clone(),
                    Some(own) => shapes
                        .iter()
                        .filter(|s| own.contains(&(s.layer.as_str(), s.rect)))
                        .cloned()
                        .collect(),
                },
                bbox,
                indices,
                frame: placed.map(|_| frame_index),
            });
        }
        let mosfets = self.mosfets();
        for stack in &stacks {
            let declared: Vec<&DeclaredRow> = stack
                .rows
                .iter()
                .filter_map(|n| view.rows.iter().find(|r| r.name == *n))
                .filter_map(|r| r.declaration.as_ref())
                .collect();
            let rows = self.technique_rows(&declared);
            let cells: Vec<techniques::Row<'_>> = rows
                .iter()
                .map(|(t, _)| techniques::Row {
                    transistors: t.as_ref().map(|t| techniques::Transistors {
                        left: names(&t.left),
                        right: t.right.as_deref().map(names),
                        dummies: int_of(&t.dummies),
                        marks: names(&t.marks),
                        butted: bool_of(&t.butted),
                    }),
                })
                .collect();
            let indices: Vec<i64> = stack.indices.iter().map(|&k| k as i64).collect();
            let naming = techniques::Naming {
                indices: Some(&indices),
                indices_tuple: false,
                frame: stack.frame.map(|f| f as i64),
            };
            let mut words = |k: usize| -> Result<String, Stop> { Ok(rows[k].1.clone()) };
            // Each check reads the nets of the layers that it reads.
            let read = |nets: (bool, bool, bool)| -> Vec<techniques::Shape<'_>> {
                stack
                    .shapes
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let (layer, net_read) = match s.layer.as_str() {
                            "diff" => ("diff", nets.0),
                            "poly" => ("poly", nets.1),
                            "tap" => ("tap", nets.2),
                            _ => ("", false),
                        };
                        techniques::Shape {
                            layer,
                            rect: s.rect,
                            net: if net_read { &s.net } else { "" },
                            id: i,
                            rect_id: i,
                        }
                    })
                    .collect()
            };
            let shapes = read((true, true, false));
            problems.extend(
                techniques::undummied(&shapes, &stack.bbox, &cells, &mosfets, naming, &mut words)
                    .map_err(|r| self.techniques_refused(r))?,
            );
            // Diffusion's nets read as none or some alone.
            let present: Vec<String> = stack
                .shapes
                .iter()
                .map(|s| {
                    if s.layer == "diff" && !s.net.is_empty() {
                        "\u{1}".to_string()
                    } else {
                        String::new()
                    }
                })
                .collect();
            let sharing: Vec<techniques::Shape<'_>> = stack
                .shapes
                .iter()
                .enumerate()
                .map(|(i, s)| techniques::Shape {
                    layer: match s.layer.as_str() {
                        "diff" => "diff",
                        "poly" => "poly",
                        "tap" => "tap",
                        _ => "",
                    },
                    rect: s.rect,
                    net: &present[i],
                    id: i,
                    rect_id: i,
                })
                .collect();
            let tech = &self.inputs.tech;
            let least = self.least_rows();
            // Each row's figures by its own class's view, as a frame may hold
            // rows of several (proposals/done/mosfet_classes.md, "Step 6 design").
            let figures = |cls: &str| -> Result<(i64, i64), Stop> {
                let view = match cls {
                    "" => None,
                    cls if tech.draws_mos_class(cls) => {
                        Some(tech.of_class(cls).map_err(|e| self.rules_failed(e))?)
                    }
                    _ => None,
                };
                let tech = view.as_ref().unwrap_or(tech);
                let width = tech.width("poly").map_err(|e| self.rules_failed(e))?;
                let end = devices::mos::dimensions(tech, least, width)
                    .map_err(|e| self.devices_failed(e))?
                    .end;
                let space = tech
                    .space("poly", Some("diff"))
                    .map_err(|e| self.rules_failed(e))?;
                Ok((end, space))
            };
            problems.extend(
                techniques::unmarked_sharing(
                    &sharing,
                    &stack.bbox,
                    &cells,
                    &mosfets,
                    naming,
                    figures,
                    &mut words,
                )
                .map_err(|r| self.techniques_refused(r))?,
            );
            let shapes = read((true, false, true));
            problems.extend(
                techniques::unbutted(&shapes, &stack.bbox, &cells, &mosfets, naming, &mut words)
                    .map_err(|r| self.techniques_refused(r))?,
            );
        }
        self.stacks = stacks;
        Ok(problems)
    }

    /// How the guard rings differ, in `shapes`, from what their statements
    /// state (`techniques::rings::unringed`).
    fn unringed(&self, view: &RowsView, shapes: &[Flat]) -> Result<Vec<String>, Stop> {
        if view.placed.rings.is_empty() {
            return Ok(Vec::new());
        }
        let given: Vec<Metal<'_>> = shapes
            .iter()
            .filter(|s| ["tap", "m1", "pplus", "nplus", "nwell"].contains(&s.layer.as_str()))
            .map(metal)
            .collect();
        let rings: Vec<techniques::rings::Ring<'_>> = view
            .placed
            .rings
            .iter()
            .map(|g| techniques::rings::Ring {
                name: &g.name,
                net: &g.net,
                kind: &g.kind,
                taps: vec![&g.top, &g.bottom],
                rows: g.rows.iter().map(String::as_str).collect(),
                columns: vec![
                    cell_tree::rect(g.left.as_option()),
                    cell_tree::rect(g.right.as_option()),
                ],
            })
            .collect();
        let rows: Vec<techniques::rings::Row<'_>> = view
            .rows
            .iter()
            .map(|r| techniques::rings::Row {
                name: &r.name,
                active: r.active,
                transistors: matches!(
                    r.declaration.as_ref().and_then(|d| d.row.as_ref()),
                    Some(declared_row::Row::Transistors(_))
                ),
            })
            .collect();
        let mut shown = |net: &str| -> Result<String, Stop> { Ok(ledare_literals::quoted(net)) };
        techniques::rings::unringed(&given, &rows, &rings, &mut shown)
            .map_err(|r| self.techniques_refused(r))
    }

    /// The cell's shapes and its placed blocks' (`_drawn`): flat where it
    /// places any, else its own.
    fn drawn_shapes(&self) -> Result<Vec<Flat>, Stop> {
        if self.drawing.cell.placements.is_empty() {
            Ok(self.own_shapes())
        } else {
            self.flat()
        }
    }

    /// The stated techniques: the rows kept clear and the shielded columns
    /// (`stated_techniques`).
    fn stated_techniques(&mut self) -> Result<Vec<String>, Stop> {
        let tech = &self.inputs.tech;
        let drawn = self.drawn_shapes()?;
        let cleared: Vec<statements::Cleared> = self
            .stated()
            .filter_map(|s| match s {
                Stated::Cleared(c) => Some(c.clone()),
                _ => None,
            })
            .collect();
        let mosfets = self.mosfets();
        let conductors = tech.conductors();
        let view = RowsView::of(self)?;
        let mut problems = Vec::new();
        let mut clearance_checks = 0;
        for stack in &self.stacks {
            let kept: Vec<statements::Cleared> = cleared
                .iter()
                .filter(|s| s.rows.first().is_some_and(|r| stack.rows.contains(r)))
                .cloned()
                .collect();
            if kept.is_empty() {
                continue;
            }
            let declared: Vec<&DeclaredRow> = stack
                .rows
                .iter()
                .filter_map(|n| view.as_ref()?.rows.iter().find(|r| r.name == *n))
                .filter_map(|r| r.declaration.as_ref())
                .collect();
            let cells: Vec<(String, Result<Vec<String>, String>)> = declared
                .iter()
                .filter_map(|row| match cell_row(row)? {
                    rows::declarations::CellRow::Transistors(t) => {
                        Some((t.name.clone(), Ok(t.names().cloned().collect())))
                    }
                    rows::declarations::CellRow::Taps(t) => Some((t.name.clone(), Err(t.net))),
                })
                .collect();
            let cells: Vec<techniques::stated_metal::Cell<'_>> = cells
                .iter()
                .map(|(name, own)| techniques::stated_metal::Cell {
                    name,
                    own: match own {
                        Ok(devices) => {
                            Own::Transistors(devices.iter().map(String::as_str).collect())
                        }
                        Err(net) => Own::Taps(net),
                    },
                })
                .collect();
            let shapes: Vec<techniques::Shape<'_>> = stack
                .shapes
                .iter()
                .enumerate()
                .map(|(i, s)| techniques::Shape {
                    layer: match s.layer.as_str() {
                        "diff" => "diff",
                        "poly" => "poly",
                        "tap" => "tap",
                        _ => "",
                    },
                    rect: s.rect,
                    net: "",
                    id: i,
                    rect_id: i,
                })
                .collect();
            let metal_of: Vec<&Flat> = drawn
                .iter()
                .filter(|s| conductors.contains(&s.layer.as_str()))
                .collect();
            let metal_view: Vec<Metal<'_>> = metal_of.iter().map(|s| metal(s)).collect();
            let points = |i: usize| -> Result<Vec<u32>, Stop> {
                Ok(metal_of[i].net.chars().map(u32::from).collect())
            };
            let mut words = |_: usize, _: Asked| -> Result<(), Stop> { Ok(()) };
            clearance_checks += 1;
            let found = techniques::stated_metal::uncleared_rows(
                &shapes,
                &stack.bbox,
                &cells,
                &kept,
                &mosfets,
                &conductors,
                &metal_view,
                &points,
                &mut words,
            )
            .map_err(|r| self.techniques_refused(r))?;
            for parts in found {
                let mut line = String::new();
                for part in parts {
                    match part {
                        Part::Text(text) => line.push_str(&text),
                        Part::Statement(k) => {
                            line.push_str(&Stated::Cleared(kept[k].clone()).to_string())
                        }
                        Part::Net(i) => line.push_str(&metal_of[i].net),
                    }
                }
                problems.push(line);
            }
        }
        self.clearance_checks += clearance_checks;
        let shielded: Vec<statements::Shielded> = self
            .stated()
            .filter_map(|s| match s {
                Stated::Shielded(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        let unstripped: Vec<&Flat> = drawn.iter().filter(|s| !s.relaxed_strip).collect();
        let shapes: Vec<spacing::Shape<'_>> = unstripped
            .iter()
            .map(|s| spacing::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let pins: Vec<(String, String, Rect)> = self
            .drawing
            .cell
            .pins
            .iter()
            .map(|p| {
                (
                    p.net.clone(),
                    p.layer.clone(),
                    cell_tree::rect(p.rect.as_option()),
                )
            })
            .collect();
        let pins: Vec<statements::Pin<'_>> = pins
            .iter()
            .map(|(net, layer, rect)| statements::Pin {
                net,
                layer,
                rect: *rect,
            })
            .collect();
        problems.extend(
            statements::unshielded_columns(tech, &shapes, &pins, &shielded).map_err(|failure| {
                match failure {
                    statements::Unshielded::Draw(failure) => self.devices_failed(failure),
                    statements::Unshielded::Refused(words) => Stop::Failed(Failure::Refused(words)),
                }
            })?,
        );
        Ok(problems)
    }

    /// The spacings stated or kept, on the drawn metals from "m2" up
    /// (`techniques::stated_metal::unspaced_nets`).
    fn spaced(&self) -> Result<Vec<String>, Stop> {
        let tech = &self.inputs.tech;
        let drawn = self.drawn_shapes()?;
        let upper: Vec<String> = tech
            .pdk()
            .layout
            .as_option()
            .map(|l| l.metals.iter().skip(1).cloned().collect())
            .unwrap_or_default();
        let shapes: Vec<Metal<'_>> = drawn
            .iter()
            .filter(|s| upper.contains(&s.layer))
            .map(metal)
            .collect();
        let spaced: Vec<statements::Spaced> = self
            .stated()
            .filter_map(|s| match s {
                Stated::Spaced(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        let mut words = |k: usize| -> Result<String, Stop> {
            Ok(Stated::Spaced(spaced[k].clone()).to_string())
        };
        techniques::stated_metal::unspaced_nets(tech, &shapes, &spaced, &mut words)
            .map_err(|r| self.techniques_refused(r))
    }

    /// The widths stated or drawn, on the cell's own shapes
    /// (`techniques::stated_metal::narrow_wires`).
    fn widened(&self) -> Result<Vec<String>, Stop> {
        let tech = &self.inputs.tech;
        let widened: Vec<statements::Widened> = self
            .stated()
            .filter_map(|s| match s {
                Stated::Widened(w) => Some(w.clone()),
                _ => None,
            })
            .collect();
        let sized: HashSet<String> = widened
            .iter()
            .flat_map(|w| statements::sized_layers(tech, w))
            .collect();
        let read = |layer: &str| {
            sized.contains(layer)
                || (tech.is_cut(layer)
                    && tech
                        .connects(layer)
                        .ok()
                        .is_some_and(|joined| joined.iter().any(|l| sized.contains(*l))))
        };
        let own = self.own_shapes();
        let shapes: Vec<Metal<'_>> = own.iter().filter(|s| read(&s.layer)).map(metal).collect();
        let mut checked = |_: usize| -> Result<(), Stop> { Ok(()) };
        let mut words = |k: usize| -> Result<String, Stop> {
            Ok(Stated::Widened(widened[k].clone()).to_string())
        };
        techniques::stated_metal::narrow_wires(tech, &shapes, &widened, &mut checked, &mut words)
            .map_err(|r| self.techniques_refused(r))
    }

    /// The shapes of each drawing of the layout's own in the cell
    /// (`_drawings`): its own, then each subcell's that it places, in the
    /// order of their paths, and each that one flattened, by its scope.
    pub(crate) fn drawings(&self) -> Result<Vec<Vec<Flat>>, Stop> {
        let mut found: Vec<(String, Vec<Flat>)> = Vec::new();
        let mut put = |scope: String, shape: Flat| match found.iter_mut().find(|(s, _)| *s == scope)
        {
            Some((_, shapes)) => shapes.push(shape),
            None => found.push((scope, vec![shape])),
        };
        for s in self.own_shapes() {
            put(s.scope.clone(), s);
        }
        if !found.iter().any(|(s, _)| s.is_empty()) {
            found.push((String::new(), Vec::new()));
        }
        let mut subcells: Vec<&crate::Placed> =
            self.placed.iter().filter(|p| p.subcell()).collect();
        subcells.sort_by(|a, b| a.name.cmp(&b.name));
        let mut moved = Vec::new();
        for p in subcells {
            let made = &p.tree.cells()[0];
            for (s, rect) in p.tree.geometry(0).shapes.iter().zip(&made.rects) {
                let rect = p
                    .transform
                    .checked_rect(rect)
                    .ok_or_else(|| self.overflow())?;
                moved.push((
                    cells::within(&p.name, &s.scope),
                    Flat {
                        layer: s.layer.clone(),
                        rect,
                        net: s.net.clone(),
                        source: s.source.to_i32(),
                        relaxed_strip: s.relaxed_strip,
                        scope: s.scope.clone(),
                    },
                ));
            }
        }
        for (scope, shape) in moved {
            match found.iter_mut().find(|(s, _)| *s == scope) {
                Some((_, shapes)) => shapes.push(shape),
                None => found.push((scope, vec![shape])),
            }
        }
        let own = found
            .iter()
            .find(|(s, _)| s.is_empty())
            .map(|(_, shapes)| shapes.clone())
            .unwrap_or_default();
        let mut drawings = vec![own];
        drawings.extend(
            found
                .into_iter()
                .filter(|(s, _)| !s.is_empty())
                .map(|(_, shapes)| shapes),
        );
        Ok(drawings)
    }

    /// The same metal over matched devices' gates (`covered`).
    fn covered(&self) -> Result<Vec<String>, Stop> {
        let covered: Vec<statements::SameMetal> = self
            .stated()
            .filter_map(|s| match s {
                Stated::SameMetal(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        let placed = if covered
            .iter()
            .any(|s| s.members.iter().any(|m| statements::by_path(m)))
        {
            self.placed_gates()?
        } else {
            Vec::new()
        };
        let drawn = self.drawn_shapes()?;
        let drawings = self.drawings()?;
        let views: Vec<Vec<Metal<'_>>> = drawings
            .iter()
            .map(|d| d.iter().map(metal).collect())
            .collect();
        let over: Vec<Metal<'_>> = drawn.iter().map(metal).collect();
        let stated: Vec<techniques::matched_gates::Stated> = covered
            .iter()
            .map(|s| techniques::matched_gates::Stated {
                members: s.members.clone(),
                coverage: match s.coverage {
                    statements::Coverage::Nothing => "none".to_string(),
                    statements::Coverage::Equal => "equal".to_string(),
                },
            })
            .collect();
        let mosfets = self.mosfets();
        let mut checked = |_: usize| -> Result<(), Stop> { Ok(()) };
        let mut words = |k: usize| -> Result<String, Stop> {
            Ok(Stated::SameMetal(covered[k].clone()).to_string())
        };
        techniques::matched_gates::covered_gates(
            &views,
            &over,
            &stated,
            &mosfets,
            &placed,
            &mut checked,
            &mut words,
        )
        .map_err(|r| self.techniques_refused(r))
    }

    /// The matched groups of the blocks that the layout places, sorted by
    /// name (`PlacedGroups.groups`): the rows' records, as every block that
    /// the program places a row of cells places.
    pub(crate) fn placed_groups(
        &self,
    ) -> Result<Vec<placed_rust_proto::ledare::rows::MatchedGroup>, Stop> {
        let Some(view) = RowsView::of(self)? else {
            return Ok(Vec::new());
        };
        let mut groups: Vec<placed_rust_proto::ledare::rows::MatchedGroup> = view
            .placed
            .rows
            .as_option()
            .map(|r| r.matched_groups.clone())
            .unwrap_or_default();
        groups.sort_by(|a, b| a.group.cmp(&b.group));
        Ok(groups)
    }

    /// Each MOSFET member of the matched groups of the blocks that the
    /// layout places, by its path, with its gates and its fingers
    /// (`PlacedGroups.gates`): the rows' records, as the rows finally
    /// stand, of the groups sorted by name, a member's fingers the count
    /// of its channels, the last of a path's. Every block that the program
    /// places a row of cells places, whose records the rows hold; none is
    /// placed by `Cell.place`, which `placed_gates` recognises in its cell.
    pub(crate) fn placed_gates(&self) -> Result<Vec<techniques::matched_gates::Placed>, Stop> {
        let groups = self.placed_groups()?;
        let mut found: Vec<techniques::matched_gates::Placed> = Vec::new();
        for group in &groups {
            for m in &group.held {
                let channels: Vec<Rect> = m
                    .channels
                    .iter()
                    .map(|c| cell_tree::rect(Some(c)))
                    .collect();
                let fingers = channels.len() as i64;
                match found.iter_mut().find(|(member, _)| *member == m.member) {
                    Some(held) => held.1 = (channels, fingers),
                    None => found.push((m.member.clone(), (channels, fingers))),
                }
            }
        }
        Ok(found)
    }

    /// Each subcell's statement of the same metal over part of a matched
    /// group that the block's own layout doesn't state whole at coverage
    /// "none" (`_unstated_partials`).
    fn unstated_partials(&self) -> Result<Vec<String>, Stop> {
        if self.part().is_some() {
            return Ok(Vec::new());
        }
        let stated: Vec<Vec<String>> = self
            .stated()
            .filter_map(|s| match s {
                Stated::SameMetal(s) if s.coverage == statements::Coverage::Nothing => {
                    let mut members = s.members.clone();
                    members.sort();
                    members.dedup();
                    Some(members)
                }
                _ => None,
            })
            .collect();
        let equal = circuit_rust_proto::ledare::match_group::Geometry::EQUAL_METAL_COVERAGE as i32;
        let mut groups: Vec<Vec<String>> = intents(self.module)
            .iter()
            .filter_map(|i| match &i.kind {
                Some(circuit_rust_proto::ledare::intent::Kind::Match(group))
                    if group.geometry.iter().any(|g| g.to_i32() == equal) =>
                {
                    let mut members = group.members.clone();
                    members.sort();
                    members.dedup();
                    Some(members)
                }
                _ => None,
            })
            .collect();
        groups.sort();
        let mut problems = Vec::new();
        for p in self.placed.iter().filter(|p| p.subcell()) {
            for partial in &p.tree.geometry(0).partial_same_metal {
                let eligible: Vec<Vec<String>> = partial
                    .eligible
                    .iter()
                    .map(|g| {
                        let mut members = g.members.clone();
                        members.sort();
                        members.dedup();
                        members
                    })
                    .collect();
                if eligible.iter().any(|g| stated.contains(g)) {
                    continue;
                }
                let mut members = partial.members.clone();
                members.sort();
                members.dedup();
                let whole: Vec<Vec<String>> = if eligible.is_empty() {
                    groups
                        .iter()
                        .filter(|g| {
                            g.len() > members.len() && members.iter().all(|m| g.contains(m))
                        })
                        .cloned()
                        .collect()
                } else {
                    eligible
                };
                let group = circuit_references::group(whole.first().unwrap_or(&members));
                let statement = Stated::SameMetal(statements::SameMetal {
                    members: partial.members.clone(),
                    coverage: statements::Coverage::Nothing,
                });
                problems.push(format!(
                    "{statement}, of the subcell `{}`: it names part of the matched group \
                     {group}, which the block's own layout doesn't state at coverage \"none\": a \
                     subcell's statement holds its own routing off the members that it draws, \
                     and the block's own layout states the group whole at \"none\", which holds \
                     the block's routing and checks the whole group's coverage",
                    cells::within(&p.name, &partial.scope)
                ));
            }
        }
        Ok(problems)
    }

    /// The dummy switches that the schematic states, each beside its
    /// switch, on the cell assembled with its subcells (`dummy_switches`).
    fn dummy_switches(&self) -> Result<Vec<String>, Stop> {
        let assembled = self.assembled()?;
        let shapes: Vec<spacing::Shape<'_>> = assembled
            .shapes
            .iter()
            .map(|(layer, rect, net)| spacing::Shape {
                layer,
                rect: *rect,
                net,
            })
            .collect();
        let switches = self.switches();
        let statements: Vec<techniques::dummy_switches::DummySwitch<'_>> = switches
            .iter()
            .map(|s| techniques::dummy_switches::DummySwitch {
                dummy: &s.dummy,
                switch: &s.switch,
                node: &s.node,
            })
            .collect();
        Ok(techniques::dummy_switches::stray_dummy_switches(
            &shapes,
            &statements,
            &self.mosfets(),
        ))
    }
}
