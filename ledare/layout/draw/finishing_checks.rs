// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `finish`'s checks that call the crates of `finish/`, each `_Finishing`'s
//! step, its reading of the layout and its words, the crate's views built of
//! the program's state as the extension built them of the Python's.

use std::collections::{HashMap, HashSet};

use cell_tree::Tree;
use draw_inputs::{Failure, Raised, raised};
use draw_rows::Object;
use geometry::{Rect, Transform};
use placed_rust_proto::ledare::rows::contact;
use placement_rust_proto::ledare::rows::{DeclaredRow, Placed as PlacedRows, declared_row};

use crate::cells::{self, Flat, Unwalked};
use crate::{Finishing, Stop, overflow_in};

/// An area that the block states fill-sensitive (`FillExclusion`): its
/// block (or legacy passive device) members, its passive rows by name, and
/// its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exclusion {
    pub members: Vec<String>,
    pub rows: Vec<String>,
    pub why: String,
}

impl std::fmt::Display for Exclusion {
    /// As fill_exclusion.py's `FillExclusion.__str__` wrote it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<String> = self
            .members
            .iter()
            .chain(&self.rows)
            .map(|m| format!("\"{m}\""))
            .collect();
        write!(
            f,
            "exclude_fill({}, why={})",
            names.join(", "),
            ledare_literals::quoted(&self.why)
        )
    }
}

/// A stack of the rows' techniques' checks: the rows of transistors and
/// taps of a frame, or of the rows, their own shapes, their box, their
/// indices among the frame's rows, and the frame's place.
#[derive(Clone, Debug)]
pub struct Stack {
    pub rows: Vec<String>,
    pub shapes: Vec<Flat>,
    pub bbox: Rect,
    pub indices: Vec<usize>,
    pub frame: Option<usize>,
}

/// A row as placed, as `NativeRow` holds what the checks read: its name,
/// its declaration, its active region, its frame and the cells that a row
/// of cells places, by their instances' names.
#[derive(Clone, Debug)]
pub struct RowView {
    pub name: String,
    pub declaration: Option<DeclaredRow>,
    pub active: Rect,
    pub frame: String,
    pub placements: Vec<String>,
}

/// The rows as placed, as `NativeRows` holds what the checks read, of the
/// placement's result: its rows, its own shapes, each shape's row, as a
/// dict of the shapes keeps them (`owners`), its frames and its message.
#[derive(Clone, Debug, Default)]
pub struct RowsView {
    pub rows: Vec<RowView>,
    pub shapes: Vec<(String, Rect, String)>,
    pub owners: Vec<(usize, String)>,
    pub frames: Vec<(String, Rect, usize, usize)>,
    pub placed: PlacedRows,
}

impl RowsView {
    /// The rows of the drawing, None where it places none.
    pub fn of(finishing: &Finishing<'_, '_>) -> Result<Option<RowsView>, Stop> {
        let Some(native) = finishing.drawing.rows.native.as_ref() else {
            return Ok(None);
        };
        let placed = native
            .placed()
            .unwrap_or(Ok(PlacedRows::default()))
            .map_err(|error| Failure::Unread(format!("the rows placed: {error}")))?;
        let declarations = match &native.rows {
            Object::Rows(declarations) => (**declarations).clone(),
            _ => Default::default(),
        };
        let mut declared: HashMap<String, DeclaredRow> = HashMap::new();
        for row in declarations.frames.iter().flat_map(|frame| &frame.rows) {
            if let rows::text::Value::Str(name) = rows::messages::native_of(row).name_value() {
                declared.entry(name).or_insert_with(|| row.clone());
            }
        }
        let none = placed_rust_proto::ledare::rows::Rows::default();
        let rows = placed.rows.as_option().unwrap_or(&none);
        let rect = |r: Option<&cell_rust_proto::ledare::Rect>| cell_tree::rect(r);
        let shapes: Vec<(String, Rect, String)> = rows
            .shapes
            .iter()
            .map(|s| (s.layer.clone(), rect(s.rect.as_option()), s.net.clone()))
            .collect();
        let mut view_rows = Vec::new();
        for (r, extra) in rows.rows.iter().zip(&placed.placed_rows) {
            view_rows.push(RowView {
                name: r.name.clone(),
                declaration: declared.get(&r.name).cloned(),
                active: rect(extra.active.as_option()),
                frame: r.frame.clone(),
                placements: extra.placements.iter().map(|p| p.name.clone()).collect(),
            });
        }
        // Each shape's row, a dict of the shapes: by the first of each
        // shape's value, its last row.
        let mut owners: Vec<(usize, String)> = Vec::new();
        let mut at: HashMap<(String, Rect, String), usize> = HashMap::new();
        for o in &rows.owners {
            let Some(shape) = usize::try_from(o.shape).ok().and_then(|k| shapes.get(k)) else {
                return Err(Stop::Failed(raised(
                    "the rows' owners",
                    "IndexError",
                    o.shape.to_string(),
                )));
            };
            match at.get(shape) {
                Some(&k) => owners[k].1 = o.row.clone(),
                None => {
                    at.insert(shape.clone(), owners.len());
                    owners.push((o.shape as usize, o.row.clone()));
                }
            }
        }
        let mut frames = Vec::new();
        let mut start = 0;
        for f in &rows.frames {
            let end = start + f.shapes.len();
            frames.push((f.name.clone(), rect(f.envelope.as_option()), start, end));
            start = end;
        }
        Ok(Some(RowsView {
            rows: view_rows,
            shapes,
            owners,
            frames,
            placed: placed.clone(),
        }))
    }
}

/// The names of a passive row's devices (`PassiveRow.names`), None of
/// another row.
fn passive_names(row: &DeclaredRow) -> Option<Vec<String>> {
    use declared_row::Row as R;
    let native = rows::messages::native_of(row);
    match (&row.row, native) {
        (Some(R::Resistors(_)), rows::native::Native::Resistors(r)) => Some(r.names()),
        (Some(R::Capacitors(c)), _) => Some(c.names.clone()),
        (Some(R::Diodes(d)), _) => Some(d.names.clone()),
        (Some(R::CapacitorUnits(_)), rows::native::Native::CapacitorUnits(u)) => Some(u.names()),
        _ => None,
    }
}

/// A block that the cell, assembled with its subcells, places: its
/// instance's name, its cell, the made cell at `at` of `tree`, and where it
/// stands.
#[derive(Clone, Copy)]
pub struct Block<'t> {
    pub name: &'t str,
    pub tree: &'t Tree,
    pub at: usize,
    pub transform: Transform,
}

/// `fill_exclusion::over_reserved`'s findings over the assembled cell together
/// with each block's box reused by `blocks_fill`'s remaining checks.
struct AssembledOverReserved {
    problems: Vec<String>,
    boxes: Vec<Rect>,
}

/// The cell assembled with the subcells that it places (`_assembled`): its
/// own shapes and each subcell's where it stands, each its layer, rectangle
/// and net, and its own blocks and those that its subcells place.
pub struct Assembled<'t> {
    pub shapes: Vec<(String, Rect, String)>,
    pub blocks: Vec<Block<'t>>,
}

/// The rules' failure `error` of the layout `name` as the Python's `Tech`
/// raised it: a rule or a layer that the descriptor lacks its TechError, a
/// ValueError, which the step says after its banner, of its class; else what
/// the step didn't catch, a traceback.
pub(crate) fn rules_stop(name: &str, error: tech::Error) -> Stop {
    match error.class() {
        tech::Class::TechError => Stop::RaisedAs("TechError", error.to_string()),
        class => raised_in(name, class.name(), &error.to_string()),
    }
}

/// An error of `class` that the step didn't catch, a traceback naming the
/// layout `name`, with `words`.
pub(crate) fn raised_in(name: &str, class: &str, words: &str) -> Stop {
    Stop::Failed(Failure::Raised(Box::new(Raised::new(
        name.as_bytes(),
        class,
        words,
    ))))
}

/// A latch-up check's refusal of the layout `name` as latchup.py once raised it:
/// of no rectangles to bound, or of one emptied, the extension's
/// ValueError.
pub(crate) fn latchup_stop(name: &str, refusal: latchup::Refusal) -> Stop {
    match refusal {
        latchup::Refusal::NoRow(row) => raised_in(name, "KeyError", &ledare_literals::quoted(&row)),
        latchup::Refusal::NoBound => {
            Stop::RaisedAs("ValueError", "no rectangles to bound".to_string())
        }
        latchup::Refusal::Emptied(empty) => Stop::RaisedAs("ValueError", empty.to_string()),
        latchup::Refusal::Edge(value) => raised_in(
            name,
            "OverflowError",
            &format!("{value}: an edge past the 64 bits that a Rect holds"),
        ),
        latchup::Refusal::Area => raised_in(name, "OverflowError", "an area past 128 bits"),
    }
}

/// A walk of the cells of the layout `name` that stopped, as the Python's
/// stopped: a coordinate past 64 bits; the recursion's limit; and an
/// instance that its block lacks, `Block.instance`'s SchematicError, a
/// ValueError, in its words.
pub(crate) fn unwalked_stop(name: &str, unwalked: Unwalked) -> Stop {
    match unwalked {
        Unwalked::Overflow => overflow_in(name),
        Unwalked::Recursion => {
            raised_in(name, "RecursionError", "maximum recursion depth exceeded")
        }
        Unwalked::NoInstance(words) => Stop::RaisedAs("SchematicError", words),
    }
}

impl Finishing<'_, '_> {
    /// The rules' failure `error` as the Python's `Tech` raised it
    /// (`rules_stop`).
    pub(crate) fn rules_failed(&self, error: tech::Error) -> Stop {
        rules_stop(&self.name, error)
    }

    /// An error of `class` that the step didn't catch, a traceback naming
    /// the layout, with `words`.
    pub(crate) fn raised(&self, class: &str, words: &str) -> Stop {
        raised_in(&self.name, class, words)
    }

    /// A walk of the cells that stopped, as the Python's stopped
    /// (`unwalked_stop`).
    pub(crate) fn unwalked(&self, unwalked: Unwalked) -> Stop {
        unwalked_stop(&self.name, unwalked)
    }

    /// `_flattened` of the drawn cell.
    pub(crate) fn flattened(&self, scoped: bool) -> Result<cells::Flattened, Stop> {
        let blocks = cells::blocks_of(&self.inputs.package);
        cells::flattened(
            &self.drawing.cell,
            &self.placed,
            self.module,
            &blocks,
            scoped,
        )
        .map_err(|u| self.unwalked(u))
    }

    /// `_flat` of the drawn cell: `_flattened`'s shapes.
    pub(crate) fn flat(&self) -> Result<Vec<Flat>, Stop> {
        Ok(self.flattened(false)?.shapes)
    }

    /// The cell's own shapes as `Flat`s, in their order.
    pub(crate) fn own_shapes(&self) -> Vec<Flat> {
        self.drawing
            .cell
            .shapes
            .iter()
            .map(|s| Flat {
                layer: s.layer.clone(),
                rect: cell_tree::rect(s.rect.as_option()),
                net: s.net.clone(),
                source: s.source.to_i32(),
                relaxed_strip: s.relaxed_strip,
                scope: s.scope.clone(),
            })
            .collect()
    }

    /// The cell's pins, each its net and its rectangle.
    fn pins_of_cell(&self) -> Vec<(String, Rect)> {
        self.drawing
            .cell
            .pins
            .iter()
            .map(|p| (p.net.clone(), cell_tree::rect(p.rect.as_option())))
            .collect()
    }

    /// The check `step` of those that call `finish/`'s crates.
    pub(crate) fn checked(&mut self, step: &str) -> Result<Vec<String>, Stop> {
        match step {
            "excluded_areas" => self.excluded_areas(),
            "crowded" => self.crowded(),
            "fill_exclusion_limit" => self.fill_exclusion_limit(),
            "unexcluded" => self.unexcluded(),
            "blocks_fill" => self.blocks_fill(),
            "plates" => {
                let flat = self.flat()?;
                let shapes = spacing_shapes(&flat);
                Ok(spacing::plate_problems(&self.inputs.tech, &shapes))
            }
            "shared_plates" => self.shared_plates(),
            "wide_stubs" => {
                let flat = self.flat()?;
                let shapes = spacing_shapes(&flat);
                spacing::wide_stub_problems(&self.inputs.tech, &shapes)
                    .map_err(|e| self.rules_failed(e))
            }
            "mos_markers" => {
                let flat = self.flat()?;
                let shapes = spacing_shapes(&flat);
                mos_markers::problems(&self.inputs.tech, &shapes).map_err(|e| self.rules_failed(e))
            }
            "unreached" => {
                let pins = self.pins_of_cell();
                let pins: Vec<(&str, Rect)> = pins.iter().map(|(n, r)| (n.as_str(), *r)).collect();
                let edges = self.edges();
                let edges: Vec<(&str, &str)> =
                    edges.iter().map(|(p, w)| (p.as_str(), *w)).collect();
                Ok(pinning::unreached(&pins, &self.bbox()?, &edges))
            }
            "misplaced" => {
                let pins = self.pins_of_cell();
                let pins: Vec<(&str, Rect)> = pins.iter().map(|(n, r)| (n.as_str(), *r)).collect();
                let edges = self.edges();
                let edges: Vec<(&str, &str)> =
                    edges.iter().map(|(p, w)| (p.as_str(), *w)).collect();
                let positions: Vec<(&str, i64)> = self
                    .drawing
                    .own
                    .positions
                    .entries()
                    .iter()
                    .map(|(p, nm)| (p.as_str(), *nm))
                    .collect();
                let bbox = self.bbox()?;
                pinning::misplaced(&pins, &bbox, &edges, &positions).map_err(
                    |pinning::UnknownEdge(word)| {
                        self.raised("KeyError", &ledare_literals::quoted(&word))
                    },
                )
            }
            "connectivity" => self.connectivity(),
            "areas" => self.areas(),
            "unringed_junctions" => {
                let stated = self.stated_junctions().to_vec();
                let native = self.latchup_native()?;
                // The ring's own rule, if the PDK states one: the marking
                // rule (`latchup_mark_source`) asks for a mark, not a ring.
                let rules = self.rules();
                let source = rules
                    .second_ring
                    .as_option()
                    .map(|s| s.source.as_str())
                    .unwrap_or("");
                Ok(latchup::unringed(native.as_ref(), &stated, source))
            }
            "latchup_marks" => self.latchup_marks(),
            "second_rings" => {
                let stated = self.stated_junctions().to_vec();
                let native = self.latchup_native()?;
                let own = self.own_shapes();
                let shapes = spacing_shapes(&own);
                let mosfets = self.mosfets();
                let figures = self
                    .rules()
                    .second_ring
                    .as_option()
                    .cloned()
                    .unwrap_or_default();
                latchup::second_rings(&shapes, native.as_ref(), &mosfets, &stated, &figures)
                    .map_err(|refusal| self.latchup_refused(refusal))
            }
            "near_taps" => {
                let flat = self.flat()?;
                let shapes = spacing_shapes(&flat);
                let rules = self.rules();
                let figures = rules.second_ring.as_option().cloned().unwrap_or_default();
                Ok(latchup::near_taps(&shapes, &rules.latchup_mark, &figures))
            }
            other => self.technique(other),
        }
    }

    /// The rows as latch-up's checks read them (`native_view`): each row's
    /// name, its active region and a row of transistors' devices, and the
    /// guard rings; None where no rows are placed.
    fn latchup_native(&self) -> Result<Option<latchup::Native>, Stop> {
        let Some(view) = RowsView::of(self)? else {
            return Ok(None);
        };
        let rows = view
            .rows
            .iter()
            .map(|r| latchup::Row {
                name: r.name.clone(),
                active: r.active,
                devices: match r.declaration.as_ref().and_then(|d| d.row.as_ref()) {
                    Some(declared_row::Row::Transistors(t)) => {
                        let mut devices = t.left.clone();
                        if let Some(right) = t.right.as_option() {
                            devices.extend(right.names.iter().cloned());
                        }
                        Some(devices)
                    }
                    _ => None,
                },
            })
            .collect();
        let rings = view
            .placed
            .rings
            .iter()
            .map(|g| latchup::Ring {
                name: g.name.clone(),
                net: g.net.clone(),
                taps: vec![g.top.clone(), g.bottom.clone()],
                rows: g.rows.clone(),
                columns: vec![
                    cell_tree::rect(g.left.as_option()),
                    cell_tree::rect(g.right.as_option()),
                ],
                around: g.around.clone(),
            })
            .collect();
        Ok(Some(latchup::Native { rows, rings }))
    }

    /// A latch-up check's refusal as latchup.py once raised it (`latchup_stop`).
    fn latchup_refused(&self, refusal: latchup::Refusal) -> Stop {
        latchup_stop(&self.name, refusal)
    }

    /// The PDK's marker over the forward-biased junctions' diffusion
    /// (`latchup_marks`), drawn in the cell, Ledare's.
    fn latchup_marks(&mut self) -> Result<Vec<String>, Stop> {
        let stated: std::collections::HashSet<String> =
            self.stated_junctions().iter().cloned().collect();
        let own = self.own_shapes();
        let shapes = spacing_shapes(&own);
        let mosfets = self.mosfets();
        let layer = self.rules().latchup_mark.clone();
        let marks = latchup::marks(&shapes, &mosfets, &stated);
        for rect in marks {
            self.drawing
                .cell
                .shapes
                .push(cell_rust_proto::ledare::Shape {
                    layer: layer.clone(),
                    rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                        x0: rect.x0,
                        y0: rect.y0,
                        x1: rect.x1,
                        y1: rect.y1,
                        ..Default::default()
                    }),
                    source: cell_rust_proto::ledare::shape::Source::GENERATED.into(),
                    ..Default::default()
                });
        }
        Ok(Vec::new())
    }

    /// The fill exclusions over the stated areas (`_excluded_areas`), drawn
    /// in the cell, and what is wrong with a statement whose members or rows
    /// aren't drawn so or whose area overlaps or touches another statement's
    /// or an unnamed placed block's exclusion.
    fn excluded_areas(&mut self) -> Result<Vec<String>, Stop> {
        let rules = self.rules().clone();
        let mut drawn: Vec<(String, Vec<String>, Rect)> = Vec::new();
        if let Some(view) = RowsView::of(self)? {
            for r in &view.rows {
                let Some(names) = r.declaration.as_ref().and_then(passive_names) else {
                    continue;
                };
                let owned: Vec<Rect> = view
                    .owners
                    .iter()
                    .filter(|(_, owner)| *owner == r.name)
                    .map(|(k, _)| view.shapes[*k].1)
                    .collect();
                let bound = Rect::bounding(owned).ok_or_else(|| {
                    Stop::RaisedAs("ValueError", "no rectangles to bound".to_string())
                })?;
                drawn.push((r.name.clone(), names, bound));
            }
        }
        let mut blocks: HashMap<String, Vec<Rect>> = HashMap::new();
        for p in &self.placed {
            let stated = self.stated_areas(p.tree, 0, &p.transform, &rules)?;
            blocks.insert(p.name.clone(), stated);
        }
        let exclusion = rules.fill_exclusion.clone();
        let space = if exclusion.is_empty() {
            0
        } else {
            self.inputs
                .tech
                .layer(&exclusion)
                .map_err(|e| self.rules_failed(e))?
                .min_space_nm
        };
        let mut indexed_areas: Vec<(usize, Exclusion, Rect)> = Vec::new();
        let mut problems = Vec::new();
        let statements: Vec<Exclusion> = self
            .drawing
            .fill_exclusions
            .iter()
            .map(|f| Exclusion {
                members: f.members.clone(),
                rows: f.rows.clone(),
                why: f.why.clone(),
            })
            .collect();
        for (index, statement) in statements.into_iter().enumerate() {
            if statement.rows.is_empty()
                && !statement.members.is_empty()
                && statement
                    .members
                    .iter()
                    .all(|m| blocks.get(m).is_some_and(|a| !a.is_empty()))
            {
                let stated: Vec<Rect> = statement
                    .members
                    .iter()
                    .flat_map(|m| blocks[m].iter().copied())
                    .collect();
                let bridged = fill_exclusion::bridges(&stated, space)
                    .map_err(|words| Stop::RaisedAs("ValueError", words))?;
                for bridge in bridged {
                    indexed_areas.push((index, statement.clone(), bridge));
                }
                continue;
            }
            let mut rects: Vec<Rect> = Vec::new();
            for member in &statement.members {
                if let Some(stated) = blocks.get(member) {
                    if stated.is_empty() {
                        problems.push(format!(
                            "{statement}: {member} states no area of its own, which the \
                             statement would merge with the others'"
                        ));
                    }
                    rects.extend(stated.iter().copied());
                    continue;
                }
                let parts: Vec<&(String, Vec<String>, Rect)> = drawn
                    .iter()
                    .filter(|(_, names, _)| names.contains(member))
                    .collect();
                if parts.is_empty() {
                    problems.push(format!(
                        "{statement}: {member} isn't drawn by a passive row"
                    ));
                }
                for (_, names, rect) in parts {
                    let mut others: Vec<&String> = names
                        .iter()
                        .filter(|n| !statement.members.contains(n))
                        .collect();
                    others.sort();
                    others.dedup();
                    if !others.is_empty() {
                        let named: Vec<&str> = others.iter().map(|s| s.as_str()).collect();
                        problems.push(format!(
                            "{statement}: {member} is drawn with {}, in one area: name {} too",
                            named.join(" and "),
                            if others.len() == 1 { "it" } else { "them" }
                        ));
                    }
                    rects.push(*rect);
                }
            }
            for row in &statement.rows {
                match drawn.iter().find(|(name, _, _)| name == row) {
                    Some((_, _, rect)) => rects.push(*rect),
                    None => {
                        problems.push(format!("{statement}: {row} isn't drawn by a passive row"))
                    }
                }
            }
            if let Some(area) = Rect::bounding(rects) {
                indexed_areas.push((index, statement, area));
            }
        }
        let words: Vec<String> = indexed_areas
            .iter()
            .map(|(_, s, _)| s.to_string())
            .collect();
        let drawn_areas: Vec<fill_exclusion::DrawnArea<'_>> = indexed_areas
            .iter()
            .zip(&words)
            .map(
                |((index, statement, rect), words)| fill_exclusion::DrawnArea {
                    statement: *index,
                    words,
                    members: &statement.members,
                    rect: *rect,
                },
            )
            .collect();
        let stated_found = if drawn_areas.is_empty() {
            Vec::new()
        } else {
            match rules.stated_fill_exclusions.first() {
                Some(layer) if !layer.is_empty() && self.draws(layer) => {
                    self.scoped_layer_shapes(layer)?
                }
                _ => Vec::new(),
            }
        };
        let stated_exclusions: Vec<fill_exclusion::StatedExclusion<'_>> = stated_found
            .iter()
            .filter(|(_, _, path, _)| !path.is_empty())
            .map(
                |(owner, cell, path, rect)| fill_exclusion::StatedExclusion {
                    owner,
                    path,
                    cell,
                    rect: *rect,
                },
            )
            .collect();
        problems.extend(fill_exclusion::overlapping(
            &drawn_areas,
            &stated_exclusions,
        ));
        let areas: Vec<(Exclusion, Rect)> = indexed_areas
            .into_iter()
            .map(|(_, statement, area)| (statement, area))
            .collect();
        for (_, area) in &areas {
            let layers =
                std::iter::once(&rules.fill_exclusion).chain(&rules.stated_fill_exclusions);
            for layer in layers {
                if !layer.is_empty() {
                    self.drawing
                        .cell
                        .shapes
                        .push(cell_rust_proto::ledare::Shape {
                            layer: layer.clone(),
                            net: String::new(),
                            rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                                x0: area.x0,
                                y0: area.y0,
                                x1: area.x1,
                                y1: area.y1,
                                ..Default::default()
                            }),
                            source: cell_rust_proto::ledare::shape::Source::GENERATED.into(),
                            ..Default::default()
                        });
                }
            }
        }
        self.areas = areas;
        Ok(problems)
    }

    /// The areas that the block placed as the made cell `at` of `tree` at
    /// `transform` states fill-sensitive (as fill_exclusion.py's `stated_areas` read them):
    /// its shapes, at any depth, of the PDK's first layer that covers only
    /// stated areas, where they stand.
    fn stated_areas(
        &self,
        tree: &Tree,
        at: usize,
        transform: &Transform,
        rules: &pdk_rust_proto::ledare::LayoutRules,
    ) -> Result<Vec<Rect>, Stop> {
        let Some(layer) = rules.stated_fill_exclusions.first() else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        for item in tree.flat(at) {
            let item = item.map_err(|_| self.overflow())?;
            if item.message(tree).layer == *layer {
                found.push(
                    transform
                        .checked_rect(&item.rect)
                        .ok_or_else(|| self.overflow())?,
                );
            }
        }
        Ok(found)
    }

    /// The stated areas, as the fill's crate reads them: each its
    /// statement's words and its rectangle.
    fn area_words(&self) -> Vec<(String, Rect)> {
        self.areas
            .iter()
            .map(|(statement, rect)| (statement.to_string(), *rect))
            .collect()
    }

    /// What breaks the fill exclusion's space in the finished cell
    /// (`fill_exclusion::crowded`), on `Cell.flat`'s shapes.
    fn crowded(&self) -> Result<Vec<String>, Stop> {
        let rules = self.rules();
        let layer = rules.fill_exclusion.clone();
        let space = rules
            .layers
            .iter()
            .find(|l| l.name == layer)
            .map_or(0, |l| l.min_space_nm);
        let flat =
            cells::cell_flat(&self.drawing.cell, &self.placed).map_err(|u| self.unwalked(u))?;
        if layer.is_empty() || space == 0 {
            return Ok(Vec::new());
        }
        for s in flat.iter().filter(|s| s.layer == layer) {
            let r = s.rect;
            for (k, (side, name)) in [
                (r.x0, "left"),
                (r.y0, "bottom"),
                (r.x1, "right"),
                (r.y1, "top"),
            ]
            .into_iter()
            .enumerate()
            {
                if i32::try_from(side).is_err() {
                    let (bound, limit) = if side < 0 {
                        ("min", i32::MIN)
                    } else {
                        ("max", i32::MAX)
                    };
                    return Err(self.raised(
                        "TypeError",
                        &format!(
                            "Value out of range: {side}, {bound} value is {limit} for argument \
                             #{} ('{name}') in Box.__init__",
                            k + 1
                        ),
                    ));
                }
            }
        }
        let corner = klayout_distance(space).map_err(|words| self.raised("TypeError", &words))?;
        let areas = self.area_words();
        let areas: Vec<fill_exclusion::Area<'_>> = areas
            .iter()
            .map(|(statement, rect)| fill_exclusion::Area {
                statement,
                rect: *rect,
            })
            .collect();
        let shapes: Vec<fill_exclusion::Flat<'_>> = flat
            .iter()
            .map(|s| fill_exclusion::Flat {
                path: &s.path,
                layer: &s.layer,
                rect: s.rect,
            })
            .collect();
        Ok(fill_exclusion::crowded(
            &shapes, &areas, &layer, space, corner,
        ))
    }

    /// Every shape of `layer` in `self.drawing.cell` and `self.placed` at any
    /// depth, where it stands, composing each shape's recorded `Shape.scope`
    /// with its placement path so flattened subcells keep their path. Each
    /// entry is `(owner, cell, path, rect)`, where `owner` is the top-level
    /// placement's name (`""` for the cell's own shapes) and `cell` is the
    /// placed block's cell name (`""` for the cell's own shapes and placed
    /// subcells).
    fn scoped_layer_shapes(
        &self,
        layer: &str,
    ) -> Result<Vec<(String, String, String, Rect)>, Stop> {
        let mut found: Vec<(String, String, String, Rect)> = Vec::new();
        for s in &self.drawing.cell.shapes {
            if s.layer == layer {
                found.push((
                    String::new(),
                    String::new(),
                    s.scope.clone(),
                    cell_tree::rect(s.rect.as_option()),
                ));
            }
        }
        for p in &self.placed {
            let cell = if p.part.is_some() { "" } else { p.tree.name(0) };
            for item in p.tree.flat(0) {
                let item = item.map_err(|_| self.overflow())?;
                let message = item.message(p.tree);
                if message.layer != layer {
                    continue;
                }
                let rect = p
                    .transform
                    .checked_rect(&item.rect)
                    .ok_or_else(|| self.overflow())?;
                let placement = cells::within(&p.name, &item.path);
                let path = if placement.is_empty() {
                    message.scope.clone()
                } else {
                    cells::within(&placement, &message.scope)
                };
                found.push((p.name.clone(), cell.to_string(), path, rect));
            }
        }
        Ok(found)
    }

    /// What passes the PDK's area limit on one merged piece of its fill
    /// exclusion layer (`LayoutRules.fill_exclusion_limit`,
    /// `fill_exclusion::oversized`), on the cell's own shapes (the units'
    /// own and the statements' boxes) and its placed blocks' and subcells'
    /// at any depth, where they stand, composing each shape's recorded
    /// `Shape.scope` with its placement path so flattened subcells keep
    /// their path. A cell drawn elsewhere has no shapes to read, so its
    /// exclusion isn't counted here (DRC still finds it). Scans untransformed
    /// first and skips the walk where nothing draws on `fill_exclusion`.
    fn fill_exclusion_limit(&self) -> Result<Vec<String>, Stop> {
        let rules = self.rules();
        let layer = rules.fill_exclusion.clone();
        let Some(limit) = rules.fill_exclusion_limit.as_option().cloned() else {
            return Ok(Vec::new());
        };
        if layer.is_empty() || !self.draws(&layer) {
            return Ok(Vec::new());
        }
        let found = self.scoped_layer_shapes(&layer)?;
        let areas = self.area_words();
        let areas: Vec<fill_exclusion::Area<'_>> = areas
            .iter()
            .map(|(statement, rect)| fill_exclusion::Area {
                statement,
                rect: *rect,
            })
            .collect();
        let shapes: Vec<fill_exclusion::Flat<'_>> = found
            .iter()
            .map(|(_, _, path, rect)| fill_exclusion::Flat {
                path,
                layer: &layer,
                rect: *rect,
            })
            .collect();
        Ok(fill_exclusion::oversized(
            &shapes,
            &areas,
            &layer,
            &limit.rule,
            limit.area_nm2,
        ))
    }

    /// What is wrong with the fill exclusions of the cell's own shapes
    /// (`fill_exclusion::unexcluded`): each MIM capacitor's bottom plate
    /// that encloses its top plate among them, of the PDK's capacitor
    /// layouts.
    fn unexcluded(&self) -> Result<Vec<String>, Stop> {
        let rules = self.rules();
        let own = self.own_shapes();
        let viewed: Vec<passive_shapes::Shape<'_>> = own
            .iter()
            .map(|s| passive_shapes::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let capacitors: Vec<(&str, &str)> = rules
            .capacitors
            .iter()
            .map(|c| (c.plate.as_str(), c.bottom.as_str()))
            .collect();
        let (found, _) = passive_shapes::plates(&viewed, &capacitors);
        let mut under: Vec<usize> = Vec::new();
        for plate in &found {
            let top = own[plate.top].rect;
            under.extend(
                plate
                    .bottoms
                    .iter()
                    .copied()
                    .filter(|&k| own[k].rect.contains(&top)),
            );
        }
        under.sort_unstable();
        under.dedup();
        let plates: Vec<Rect> = under.iter().map(|&k| own[k].rect).collect();
        let shapes: Vec<(&str, Rect)> = own.iter().map(|s| (s.layer.as_str(), s.rect)).collect();
        let stated: Vec<&str> = rules
            .stated_fill_exclusions
            .iter()
            .map(String::as_str)
            .collect();
        let areas = self.area_words();
        let areas: Vec<fill_exclusion::Area<'_>> = areas
            .iter()
            .map(|(statement, rect)| fill_exclusion::Area {
                statement,
                rect: *rect,
            })
            .collect();
        Ok(fill_exclusion::unexcluded(
            &shapes,
            &rules.fill_exclusion,
            &stated,
            &plates,
            &areas,
        ))
    }

    /// What passes a PDK's cap on the top plate over one merged bottom
    /// plate of MIM capacitors (`shared_plates::overloaded`), on the cell's
    /// own shapes and the cells that it places, at any depth, where they
    /// stand, as `Cell.flat` gives them, each its path and the name of the
    /// cell that draws it: each piece of a capacitor's bottom plate's metal
    /// that holds more top plate than its descriptor's limit
    /// (`CapacitorLayout.shared_plate`). It first scans the cell's own
    /// shapes and each placed tree's cells' shape lists, untransformed, for
    /// a top plate's layer; where that scan finds none, it skips the
    /// transformed walk of the placed hierarchy and the measure. Else it
    /// walks the hierarchy once and keeps the shapes on the plates' layers
    /// alone.
    fn shared_plates(&self) -> Result<Vec<String>, Stop> {
        let limits: Vec<shared_plates::Limit<'_>> = self
            .inputs
            .tech
            .pdk()
            .layout
            .capacitors
            .iter()
            .filter_map(|c| {
                c.shared_plate.as_option().map(|s| shared_plates::Limit {
                    plate: c.plate.as_str(),
                    bottom: c.bottom.as_str(),
                    rule: s.rule.as_str(),
                    area_nm2: s.top_plate_area_nm2,
                })
            })
            .collect();
        let tops: Vec<&str> = limits.iter().map(|l| l.plate).collect();
        let drawn = self
            .drawing
            .cell
            .shapes
            .iter()
            .any(|s| tops.contains(&s.layer.as_str()))
            || self.placed.iter().any(|p| {
                (0..p.tree.cells().len()).any(|at| {
                    p.tree
                        .geometry(at)
                        .shapes
                        .iter()
                        .any(|s| tops.contains(&s.layer.as_str()))
                })
            });
        if !drawn {
            return Ok(Vec::new());
        }
        let read = |layer: &str| limits.iter().any(|l| l.plate == layer || l.bottom == layer);
        // Each shape's path, its cell's name, its layer and its rectangle.
        let mut found: Vec<(String, String, String, Rect)> = Vec::new();
        for s in &self.drawing.cell.shapes {
            if read(&s.layer) {
                found.push((
                    String::new(),
                    String::new(),
                    s.layer.clone(),
                    cell_tree::rect(s.rect.as_option()),
                ));
            }
        }
        for p in &self.placed {
            for item in p.tree.flat(0) {
                let item = item.map_err(|_| self.overflow())?;
                let message = item.message(p.tree);
                if !read(&message.layer) {
                    continue;
                }
                let rect = p
                    .transform
                    .checked_rect(&item.rect)
                    .ok_or_else(|| self.overflow())?;
                found.push((
                    cells::within(&p.name, &item.path),
                    p.tree.name(item.cell).to_string(),
                    message.layer.clone(),
                    rect,
                ));
            }
        }
        let shapes: Vec<shared_plates::Flat<'_>> = found
            .iter()
            .map(|(path, cell, layer, rect)| shared_plates::Flat {
                path,
                cell,
                layer,
                rect: *rect,
            })
            .collect();
        Ok(shared_plates::overloaded(&shapes, &limits))
    }

    /// The cell assembled with the subcells that it places (`_assembled`).
    pub(crate) fn assembled(&self) -> Result<Assembled<'_>, Stop> {
        let mut shapes: Vec<(String, Rect, String)> = self
            .drawing
            .cell
            .shapes
            .iter()
            .map(|s| {
                (
                    s.layer.clone(),
                    cell_tree::rect(s.rect.as_option()),
                    s.net.clone(),
                )
            })
            .collect();
        let mut blocks = Vec::new();
        for p in &self.placed {
            if !p.subcell() {
                blocks.push(Block {
                    name: &p.name,
                    tree: p.tree,
                    at: 0,
                    transform: p.transform,
                });
                continue;
            }
            let made = &p.tree.cells()[0];
            let geometry = p.tree.geometry(0);
            for (s, rect) in geometry.shapes.iter().zip(&made.rects) {
                let moved = p
                    .transform
                    .checked_rect(rect)
                    .ok_or_else(|| self.overflow())?;
                shapes.push((s.layer.clone(), moved, s.net.clone()));
            }
            for child in &made.instances {
                let transform = child
                    .transform
                    .checked_then(&p.transform)
                    .ok_or_else(|| self.overflow())?;
                blocks.push(Block {
                    name: &child.name,
                    tree: p.tree,
                    at: child.cell,
                    transform,
                });
            }
        }
        Ok(Assembled { shapes, blocks })
    }

    /// A block's box where it stands (`Instance.bbox`).
    fn block_box(&self, block: &Block<'_>) -> Result<Rect, Stop> {
        let inner = cells::bounds(block.tree, block.at)
            .map_err(|u| self.unwalked(u))?
            .ok_or_else(|| {
                // `Instance.bbox`'s CellError.
                Stop::RaisedAs(
                    "CellError",
                    format!("{} is empty", block.tree.name(block.at)),
                )
            })?;
        block
            .transform
            .checked_rect(&inner)
            .ok_or_else(|| self.overflow())
    }

    /// The PDK's fill rings, by layer, as a dict of them keeps them.
    fn fill_rings(&self) -> Vec<(String, i64)> {
        let mut rings: Vec<(String, i64)> = Vec::new();
        if let Some(fill) = self
            .inputs
            .tech
            .pdk()
            .verification
            .as_option()
            .and_then(|v| v.fill.as_option())
        {
            for f in &fill.layers {
                match rings.iter_mut().find(|(l, _)| *l == f.layer) {
                    Some(held) => held.1 = f.edge_nm,
                    None => rings.push((f.layer.clone(), f.edge_nm)),
                }
            }
        }
        rings
    }

    /// `fill_exclusion::over_reserved` over `assembled` (`blocks_fill`'s first
    /// check), returning its problems together with the blocks' boxes that
    /// `blocks_fill`'s remaining checks reuse.
    fn assembled_over_reserved(
        &self,
        assembled: &Assembled<'_>,
        rings: &[(&str, i64)],
    ) -> Result<AssembledOverReserved, Stop> {
        // over_reserved: each block's box, its transform, its cell's
        // shapes, flat, in its cell, and its pins where they are.
        let mut boxes = Vec::new();
        let mut flats: Vec<Vec<(String, Rect)>> = Vec::new();
        let mut pins: Vec<Vec<(String, Rect)>> = Vec::new();
        for b in &assembled.blocks {
            boxes.push(self.block_box(b)?);
            let mut flat = Vec::new();
            for item in b.tree.flat(b.at) {
                let item = item.map_err(|_| self.overflow())?;
                flat.push((item.message(b.tree).layer.clone(), item.rect));
            }
            flats.push(flat);
            let mut placed = Vec::new();
            for pin in cells::pins(b.tree, b.at) {
                let rect = b
                    .transform
                    .checked_rect(&cell_tree::rect(pin.rect.as_option()))
                    .ok_or_else(|| self.overflow())?;
                placed.push((pin.layer.clone(), rect));
            }
            pins.push(placed);
        }
        let flats_ref: Vec<Vec<(&str, Rect)>> = flats
            .iter()
            .map(|f| f.iter().map(|(l, r)| (l.as_str(), *r)).collect())
            .collect();
        let pins_ref: Vec<Vec<(&str, Rect)>> = pins
            .iter()
            .map(|f| f.iter().map(|(l, r)| (l.as_str(), *r)).collect())
            .collect();
        let names: Vec<&str> = assembled.blocks.iter().map(|b| b.tree.name(b.at)).collect();
        let blocks: Vec<fill_exclusion::Block<'_>> = assembled
            .blocks
            .iter()
            .enumerate()
            .map(|(k, b)| fill_exclusion::Block {
                name: b.name,
                cell: names[k],
            })
            .collect();
        let reserving: Vec<fill_exclusion::Reserving<'_>> = (0..blocks.len())
            .map(|k| fill_exclusion::Reserving {
                block: blocks[k],
                bbox: boxes[k],
                transform: assembled.blocks[k].transform,
                shapes: &flats_ref[k],
                pins: &pins_ref[k],
            })
            .collect();
        let cell: Vec<fill_exclusion::Shape<'_>> = assembled
            .shapes
            .iter()
            .map(|(layer, rect, _)| fill_exclusion::Shape { layer, rect: *rect })
            .collect();
        // The metals that blocks route on, over which a parent's metal stands
        // on a block's fill, which gives way to it.
        let crossed: Vec<&str> = self
            .inputs
            .tech
            .pdk()
            .layout
            .metals
            .iter()
            .map(String::as_str)
            .collect();
        let problems = fill_exclusion::over_reserved(&cell, &reserving, rings, &crossed).map_err(
            |o| match o {
                fill_exclusion::Overflow::Negated => {
                    self.raised("OverflowError", "Python int too large to convert to C long")
                }
                fill_exclusion::Overflow::Grown => self.raised(
                    "OverflowError",
                    "a coordinate past the 64 bits that a Rect or a Transform holds",
                ),
            },
        )?;
        Ok(AssembledOverReserved { problems, boxes })
    }

    /// `fill_exclusion::over_reserved` over the cell assembled with its
    /// subcells, as fill_exclusion.py's `over_reserved` of `layout._assembled()` was.
    pub(crate) fn over_reserved(&self) -> Result<Vec<String>, Stop> {
        let rings = self.fill_rings();
        let rings: Vec<(&str, i64)> = rings.iter().map(|(l, n)| (l.as_str(), *n)).collect();
        let assembled = self.assembled()?;
        Ok(self.assembled_over_reserved(&assembled, &rings)?.problems)
    }

    /// The fill's checks of the blocks placed, over the cell assembled with
    /// its subcells (`blocks_fill`).
    fn blocks_fill(&self) -> Result<Vec<String>, Stop> {
        let rules = self.rules().clone();
        let rings = self.fill_rings();
        let rings: Vec<(&str, i64)> = rings.iter().map(|(l, n)| (l.as_str(), *n)).collect();
        let assembled = self.assembled()?;
        let AssembledOverReserved {
            mut problems,
            boxes,
        } = self.assembled_over_reserved(&assembled, &rings)?;
        let names: Vec<&str> = assembled.blocks.iter().map(|b| b.tree.name(b.at)).collect();
        let blocks: Vec<fill_exclusion::Block<'_>> = assembled
            .blocks
            .iter()
            .enumerate()
            .map(|(k, b)| fill_exclusion::Block {
                name: b.name,
                cell: names[k],
            })
            .collect();
        let areas = self.area_words();
        let mut stated: Vec<Vec<Rect>> = Vec::new();
        if !areas.is_empty() {
            for b in &assembled.blocks {
                stated.push(self.stated_areas(b.tree, b.at, &b.transform, &rules)?);
            }
        }
        let reaching: Vec<fill_exclusion::Reaching<'_>> = if areas.is_empty() {
            Vec::new()
        } else {
            (0..blocks.len())
                .map(|k| fill_exclusion::Reaching {
                    block: blocks[k],
                    bbox: boxes[k],
                    stated: &stated[k],
                })
                .collect()
        };
        let areas: Vec<fill_exclusion::Area<'_>> = areas
            .iter()
            .map(|(statement, rect)| fill_exclusion::Area {
                statement,
                rect: *rect,
            })
            .collect();
        problems.extend(fill_exclusion::reaching_fill(&areas, &reaching, &rings));
        Ok(problems)
    }

    /// The shapes' connectivity (`connectivity`): the n-wells' nets, which
    /// the records give the cell's own n-wells, the shorts, opens and
    /// stray cuts, the floating pieces, one net's notches, and the placed
    /// blocks' n-wells tied from outside them.
    fn connectivity(&mut self) -> Result<Vec<String>, Stop> {
        let tech = &self.inputs.tech;
        let flat = self.flattened(false)?;
        let shapes = spacing_shapes(&flat.shapes);
        // The n-wells' nets by rectangle, as a dict of them keeps them: by
        // the first of a rectangle's place, its last net; found by an index,
        // not a scan (commit dacb8fe9f).
        let wells: Vec<(Rect, String)> = {
            let mut found: Vec<(Rect, String)> = Vec::new();
            let mut at: HashMap<Rect, usize> = HashMap::new();
            for (k, net) in connectivity::well_nets(&shapes) {
                let rect = shapes[k].rect;
                match at.get(&rect) {
                    Some(&i) => found[i].1 = net.to_string(),
                    None => {
                        at.insert(rect, found.len());
                        found.push((rect, net.to_string()));
                    }
                }
            }
            found
        };
        let own_pins: Vec<(String, Rect, String)> = self
            .drawing
            .cell
            .pins
            .iter()
            .map(|p| {
                (
                    p.layer.clone(),
                    cell_tree::rect(p.rect.as_option()),
                    p.net.clone(),
                )
            })
            .collect();
        let pins: Vec<spacing::Shape<'_>> = own_pins
            .iter()
            .map(|(layer, rect, net)| spacing::Shape {
                layer,
                rect: *rect,
                net,
            })
            .collect();
        let exports: &[spacing::Shape<'_>] = if self.part().is_some() { &pins } else { &[] };
        // An open of a net whose region the drawing's rows draw without a
        // contact says so, and how to keep its contact, whatever metal of
        // the net no join reached it by (rows/uncontacted.rs's `open`); the
        // joins that ask for its contact are refused before, in the
        // expansion and the script's host. Every other open keeps its words.
        let view = RowsView::of(self)?;
        let none = placed_rust_proto::ledare::rows::Rows::default();
        let placed = (view.as_ref())
            .and_then(|v| v.placed.rows.as_option())
            .unwrap_or(&none);
        let mut problems: Vec<String> = connectivity::check(&shapes, tech, exports)
            .map_err(|e| self.rules_failed(e))?
            .into_iter()
            .map(|p| {
                // The open's net, as connectivity carries it, never read
                // back out of its words, which a net's own name may hold.
                let bare = (p.kind == "open")
                    .then(|| rows::uncontacted::open(&placed.rows, &p.net))
                    .flatten();
                match bare {
                    Some(words) => format!("{}: {words}", p.message),
                    None => p.message,
                }
            })
            .collect();
        let placed: Vec<connectivity::PlacedPin<'_>> = flat
            .pins
            .iter()
            .map(|p| connectivity::PlacedPin {
                instance: &p.path,
                port: &p.port,
                pin: spacing::Shape {
                    layer: &p.layer,
                    rect: p.rect,
                    net: &p.net,
                },
                elsewhere: p.external,
            })
            .collect();
        problems.extend(
            connectivity::floating(&shapes, tech, &pins, &placed)
                .map_err(|e| self.rules_failed(e))?
                .into_iter()
                .map(|p| p.message),
        );
        let sites = connectivity::notch_sites::<std::convert::Infallible>(&shapes, tech, None)
            .map_err(|refusal| match refusal {
                connectivity::Refusal::Rules(error) => self.rules_failed(error),
                connectivity::Refusal::Grown => self.raised(
                    "OverflowError",
                    "a coordinate past the 64 bits that a Rect or a Transform holds",
                ),
                connectivity::Refusal::Emptied(empty) => {
                    Stop::RaisedAs("ValueError", empty.to_string())
                }
                connectivity::Refusal::Edge(value) => self.raised(
                    "OverflowError",
                    &format!("{value}: an edge past the 64 bits that a Rect holds"),
                ),
                connectivity::Refusal::KLayout(words) => self.raised("TypeError", &words),
                connectivity::Refusal::Asked(never) => match never {},
            })?;
        problems.extend(sites.into_iter().map(|s| s.problem.message));
        problems.extend(self.outside_tied_wells(&wells)?);
        self.well_nets = wells;
        Ok(problems)
    }

    /// Each piece of the routing's merged metal, the cell's own and its
    /// placed cells' at any depth, under its layer's least area, but one
    /// that holds a pin of a placed cell drawn elsewhere, whose metal the
    /// walk holds its pins in place of
    /// (`areas::small`): of a subcell's own drawing, only the pieces of the
    /// nets that it holds within its cut, as one that crosses the cut, its
    /// port, the cell that places it may join with metal of its own, and
    /// that cell measures it merged, the subcell flattened into it; in words
    /// of the row's contact that it holds, at the row's place, where it
    /// holds a source's or drain's contact of a row of the cell's, as no
    /// wire, rail or strap took it, which passes where the drawing's rows
    /// stand unrouted (`Drawing.unrouted`, `finish_placed`'s fixtures').
    fn areas(&self) -> Result<Vec<String>, Stop> {
        let tech = &self.inputs.tech;
        let flat = self.flattened(false)?;
        let shapes = spacing_shapes(&flat.shapes);
        let found = areas::small(&shapes, tech).map_err(|e| self.rules_failed(e))?;
        let mut problems: Vec<String> = found
            .corners
            .iter()
            .map(|corner| areas::corner_words(corner, &shapes))
            .collect();
        if found.small.is_empty() {
            return Ok(problems);
        }
        // The nets that cross a subcell's cut, looked up once for every
        // small piece.
        let crossing: HashSet<&str> = self
            .part()
            .map(|part| part.ports.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let script = matches!(self.inputs.source, draw_inputs::Source::Script(_));
        let view = RowsView::of(self)?;
        let none = placed_rust_proto::ledare::rows::Rows::default();
        let placed = view
            .as_ref()
            .and_then(|v| v.placed.rows.as_option())
            .unwrap_or(&none);
        // The rows' source and drain contacts' windows, each with its row's
        // index and its own, the rows' declarations by name, and the rows'
        // own shapes, which the drawing's rows drew, indexed once for every
        // small piece.
        let mut at_contact: Vec<(usize, usize)> = Vec::new();
        let mut windows: Vec<(&str, &str, Rect)> = Vec::new();
        for (r, row) in placed.rows.iter().enumerate() {
            for (c, found) in row.contacts.iter().enumerate() {
                if found.kind.as_known() != Some(contact::Kind::SD) {
                    continue;
                }
                if let Some(shape) = found.shape.as_option() {
                    at_contact.push((r, c));
                    windows.push((
                        shape.layer.as_str(),
                        shape.net.as_str(),
                        cell_tree::rect(shape.rect.as_option()),
                    ));
                }
            }
        }
        let contacts = areas::Windows::new(windows);
        let declared: HashMap<&str, &DeclaredRow> = view
            .as_ref()
            .map(|v| {
                v.rows
                    .iter()
                    .filter_map(|r| Some((r.name.as_str(), r.declaration.as_ref()?)))
                    .collect()
            })
            .unwrap_or_default();
        let owned: HashSet<(&str, Rect, &str)> = view
            .as_ref()
            .map(|v| {
                v.shapes
                    .iter()
                    .map(|(layer, rect, net)| (layer.as_str(), *rect, net.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        // The pins of the placed cells drawn elsewhere, which the walk holds
        // in place of their metal (`ExternalGds`), so that a piece that holds
        // one is the cell's, whose metal there the walk can't measure.
        let elsewhere = areas::Windows::new(
            flat.pins
                .iter()
                .filter(|p| p.external)
                .map(|p| (p.layer.as_str(), p.net.as_str(), p.rect))
                .collect(),
        );
        for piece in &found.small {
            if crossing.contains(piece.net) {
                continue;
            }
            if elsewhere.holding(piece, &shapes, false).is_some() {
                continue;
            }
            let at = contacts
                .holding(piece, &shapes, true)
                .map(|j| at_contact[j]);
            // A pad of the rows' own, where the rows stand unrouted, as
            // `finish_placed`'s fixtures stand them, which only routing
            // sizes.
            let rows_own = piece
                .shapes
                .iter()
                .all(|&k| owned.contains(&(shapes[k].layer, shapes[k].rect, shapes[k].net)));
            if at.is_some() && rows_own && self.drawing.unrouted {
                continue;
            }
            let contact = at.and_then(|(r, c)| {
                let row = &placed.rows[r];
                let native = rows::messages::native_of(declared.get(row.name.as_str())?);
                let rows::native::Native::Cell(cell) = &native else {
                    return None;
                };
                let code =
                    rows::declarations::located(&native.source().map(str::to_string), &cell.code());
                Some((code, row.name.clone(), row.contacts[c].name.clone()))
            });
            let contact = contact.as_ref().map(|(row, name, contact)| areas::Contact {
                row,
                name,
                contact,
                script,
            });
            problems.push(areas::words(piece, contact));
        }
        Ok(problems)
    }

    /// What is wrong with the placed blocks' n-wells (`outside_tied_wells`):
    /// one that only the cell's taps tie.
    fn outside_tied_wells(&self, wells: &[(Rect, String)]) -> Result<Vec<String>, Stop> {
        let by_rect: HashMap<&Rect, &String> = wells.iter().map(|(r, net)| (r, net)).collect();
        let mut problems = Vec::new();
        for (path, rect, net) in self.placed_wells()? {
            if !net.is_empty() {
                continue;
            }
            if let Some(tied) = by_rect.get(&rect) {
                problems.push(format!(
                    "{path}'s n-well at {rect} is tied to {tied} by taps outside its block \
                     alone: a placed block ties its n-wells with taps of its own, whose net \
                     they carry"
                ));
            }
        }
        Ok(problems)
    }

    /// The n-wells of the blocks that the cell places, at any depth, its
    /// subcells' blocks among them, where they stand, each with its block's
    /// path and its net in the block's cell (`_placed_wells`).
    fn placed_wells(&self) -> Result<Vec<(String, Rect, String)>, Stop> {
        let mut found = Vec::new();
        for p in &self.placed {
            let mut blocks: Vec<(String, usize, Transform)> = Vec::new();
            if p.subcell() {
                for child in &p.tree.cells()[0].instances {
                    let t = child
                        .transform
                        .checked_then(&p.transform)
                        .ok_or_else(|| self.overflow())?;
                    blocks.push((child.name.clone(), child.cell, t));
                }
            } else {
                blocks.push((p.name.clone(), 0, p.transform));
            }
            for (name, at, transform) in blocks {
                for item in p.tree.flat(at) {
                    let item = item.map_err(|_| self.overflow())?;
                    let message = item.message(p.tree);
                    if message.layer != connectivity::NWELL {
                        continue;
                    }
                    let path = cells::within(&name, &item.path);
                    let rect = transform
                        .checked_rect(&item.rect)
                        .ok_or_else(|| self.overflow())?;
                    found.push((path, rect, message.net.clone()));
                }
            }
        }
        Ok(found)
    }
}

/// `shapes` as the spacing crate's, which connectivity reads too.
pub fn spacing_shapes(shapes: &[Flat]) -> Vec<spacing::Shape<'_>> {
    shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect()
}

/// A distance as KLayout's `Region.space_check` reads an int argument
/// (`klayout_distance`): its low 64 bits, refused past 32.
pub(crate) fn klayout_distance(value: i64) -> Result<i64, String> {
    let read = value as u64;
    if read > u64::from(u32::MAX) {
        return Err(format!(
            "Value out of range: {read}, max value is {} for argument #1 ('d') in \
             Region.space_check",
            u32::MAX
        ));
    }
    Ok(read as i64)
}
