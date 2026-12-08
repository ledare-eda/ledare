// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs the unfinished-placement checks of `rows_check_test` over a
//! `ledare.draw.Placed` message and its `ledare.rows.Declarations` without
//! Python's `Layout`, `connectivity`, or `techniques` bindings
//! (proposals/done/layout_in_rust.md, step 17):
//!
//! - off-grid shapes (`tech.grid()`);
//! - guard rings (`techniques::rings::unringed`);
//! - per-frame row dummies, butted taps, and diffusion sharing marks
//!   (`techniques::{undummied, unbutted, unmarked_sharing}` after
//!   `techniques::rings::without_columns`);
//! - shorts among shapes (`connectivity::check`, `kind == "short"`);
//! - MOSFET marker bands (`mos_markers::problems`, `finish`'s check);
//! - unlanded `m1` pieces below `tech.area("m1")` that overlap no row contact.
//!
//! Writes one problem per line to `--output` (or stdout if omitted) and exits
//! 0 when the check runs to completion (1 on unreadable inputs or internal
//! error, 2 on bad flags).

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;

use buffa::Message;
use cell_rust_proto::ledare::Rect as RectMessage;
use circuit_rust_proto::ledare::{Mosfet, Package, device, module};
use draw_placed_rust_proto::ledare::draw::Placed;
use geometry::{Rect, regions, union_area};
use ledare_literals::quoted;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredRow, Placed as PlacedRows, declared_row,
};
use tech::{LeastRows, Tech};
use techniques::stated_metal::Metal;

#[derive(Default)]
struct Args {
    placed: Option<OsString>,
    declarations: Option<OsString>,
    circuit: Option<OsString>,
    pdk_descriptor: Option<OsString>,
    output: Option<OsString>,
}

fn parse_args(argv: &[OsString]) -> Result<Args, String> {
    let mut args = Args::default();
    let mut index = 0;
    while index < argv.len() {
        let raw = argv[index].as_bytes();
        let (flag_bytes, value) = match raw.iter().position(|&b| b == b'=') {
            Some(at) => (
                &raw[..at],
                OsString::from(OsStr::from_bytes(&raw[at + 1..])),
            ),
            None => {
                if index + 1 >= argv.len() {
                    return Err(format!(
                        "missing value for {}",
                        argv[index].to_string_lossy()
                    ));
                }
                index += 1;
                (raw, argv[index].clone())
            }
        };
        index += 1;
        let flag = std::str::from_utf8(flag_bytes).map_err(|_| {
            format!(
                "unknown flag {}",
                OsStr::from_bytes(flag_bytes).to_string_lossy()
            )
        })?;
        match flag {
            "--placed" => args.placed = Some(value),
            "--declarations" => args.declarations = Some(value),
            "--circuit" => args.circuit = Some(value),
            "--pdk-descriptor" => args.pdk_descriptor = Some(value),
            "--output" => args.output = Some(value),
            other => return Err(format!("unknown flag {other}")),
        }
    }
    for (flag, present) in [
        ("--placed", args.placed.is_some()),
        ("--declarations", args.declarations.is_some()),
        ("--circuit", args.circuit.is_some()),
        ("--pdk-descriptor", args.pdk_descriptor.is_some()),
    ] {
        if !present {
            return Err(format!("missing required flag {flag}"));
        }
    }
    Ok(args)
}

/// The message in the file `path`, to no limit of buffa's (`build_decode`).
fn decoded<M: Message + Default>(path: &OsStr) -> Result<M, String> {
    let bytes = std::fs::read(std::path::Path::new(path))
        .map_err(|error| format!("{}: {error}", path.to_string_lossy()))?;
    build_decode::decode(&bytes).map_err(|error| format!("{}: {error}", path.to_string_lossy()))
}

fn rect_of(rect: Option<&RectMessage>) -> Rect {
    match rect {
        Some(r) => Rect::new(r.x0, r.y0, r.x1, r.y1),
        None => Rect::new(0, 0, 0, 0),
    }
}

struct OwnedShape {
    layer: String,
    rect: Rect,
    net: String,
}

fn cell_row(row: &DeclaredRow) -> Option<rows::declarations::CellRow> {
    match rows::messages::native_of(row) {
        rows::native::Native::Cell(cell) => Some(cell),
        _ => None,
    }
}

fn int_of(value: &rows::text::Value) -> i64 {
    match value {
        rows::text::Value::Int(n) => *n,
        rows::text::Value::Bool(b) => i64::from(*b),
        _ => 0,
    }
}

fn bool_of(value: &rows::text::Value) -> bool {
    match value {
        rows::text::Value::Bool(b) => *b,
        rows::text::Value::Int(n) => *n != 0,
        _ => false,
    }
}

fn names(items: &[String]) -> Vec<&str> {
    items.iter().map(String::as_str).collect()
}

fn mosfets_of(package: &Package) -> Result<Vec<(String, Mosfet)>, String> {
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| format!("the circuit has no module {}", package.top))?;
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        return Ok(Vec::new());
    };
    Ok(netlist
        .devices
        .iter()
        .filter_map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => Some((d.name.clone(), (**m).clone())),
            _ => None,
        })
        .collect())
}

fn m1_pieces(shapes: &[OwnedShape]) -> Vec<(String, Vec<Rect>)> {
    let mut nets: Vec<&str> = Vec::new();
    let mut by_net: HashMap<&str, Vec<Rect>> = HashMap::new();
    for shape in shapes.iter().filter(|s| s.layer == "m1") {
        by_net
            .entry(shape.net.as_str())
            .or_insert_with(|| {
                nets.push(shape.net.as_str());
                Vec::new()
            })
            .push(shape.rect);
    }
    let mut pieces = Vec::new();
    for net in nets {
        let rects = &by_net[net];
        for group in regions(rects) {
            pieces.push((
                net.to_string(),
                group.into_iter().map(|i| rects[i]).collect(),
            ));
        }
    }
    pieces
}

fn check(
    placed: &Placed,
    raw_declarations: &Declarations,
    package: &Package,
    tech: &Tech,
) -> Result<Vec<String>, String> {
    let grid = tech.grid();
    let cell_shapes: Vec<OwnedShape> = placed
        .cell
        .as_option()
        .map(|cell| {
            cell.shapes
                .iter()
                .map(|s| OwnedShape {
                    layer: s.layer.clone(),
                    rect: rect_of(s.rect.as_option()),
                    net: s.net.clone(),
                })
                .collect()
        })
        .unwrap_or_default();

    let mut problems: Vec<String> = Vec::new();
    for s in &cell_shapes {
        let r = s.rect;
        if [r.x0, r.y0, r.x1, r.y1]
            .into_iter()
            .any(|v| v.rem_euclid(grid) != 0)
        {
            problems.push(format!(
                "off the {grid} nm grid: {} {r} ({})",
                s.layer, s.net
            ));
        }
    }

    let mosfets = mosfets_of(package)?;
    let declarations = rows::from_message::declared(raw_declarations)
        .map_err(|failure| format!("invalid --declarations: {failure:?}"))?;
    let mut declared: HashMap<String, DeclaredRow> = HashMap::new();
    let mut declared_frames: HashSet<&str> = HashSet::new();
    let mut declared_row_frame: HashMap<String, &str> = HashMap::new();
    for frame in &declarations.frames {
        if !frame.name.is_empty() {
            declared_frames.insert(frame.name.as_str());
        }
        for row in &frame.rows {
            if let rows::text::Value::Str(name) = rows::messages::native_of(row).name_value() {
                declared.entry(name.clone()).or_insert_with(|| row.clone());
                declared_row_frame
                    .entry(name)
                    .or_insert(frame.name.as_str());
            }
        }
    }

    let empty_placed = PlacedRows::default();
    let rows_placed = placed.rows.as_option().unwrap_or(&empty_placed);
    let empty_rows = Rows::default();
    let native_rows = rows_placed.rows.as_option().unwrap_or(&empty_rows);
    let row_shapes: Vec<(String, Rect, String)> = native_rows
        .shapes
        .iter()
        .map(|s| (s.layer.clone(), rect_of(s.rect.as_option()), s.net.clone()))
        .collect();

    // Strip guard ring columns' shapes before checking row bands, matching
    // `finish`'s (`techniques::rings::without_columns`).
    let mut columns: Vec<(String, Rect)> = Vec::new();
    for ring in &rows_placed.rings {
        for &k in &ring.shapes {
            let (layer, rect, _) = usize::try_from(k)
                .ok()
                .and_then(|idx| row_shapes.get(idx))
                .ok_or_else(|| format!("ring {} shape index {k} out of range", ring.name))?;
            columns.push((layer.clone(), *rect));
        }
    }
    let rows_only: Vec<&OwnedShape> = if columns.is_empty() {
        cell_shapes.iter().collect()
    } else {
        let rects: Vec<Rect> = cell_shapes.iter().map(|s| s.rect).collect();
        let kept = techniques::rings::without_columns(&rects, &columns, |i| {
            Ok::<String, Infallible>(cell_shapes[i].layer.clone())
        })
        .unwrap_or_else(|never| match never {});
        kept.into_iter().map(|i| &cell_shapes[i]).collect()
    };

    // Every placed row must match a declared row, and every placed frame and
    // row frame must match the declarations' frames, before checking bands.
    for r in &native_rows.rows {
        if !declared.contains_key(&r.name) {
            return Err(format!("placed row {} has no declaration", quoted(&r.name)));
        }
    }
    for frame in &native_rows.frames {
        if !declared_frames.contains(frame.name.as_str()) {
            return Err(format!(
                "placed frame {} has no declaration",
                quoted(&frame.name),
            ));
        }
    }
    if !declared_frames.is_empty() && native_rows.frames.is_empty() {
        return Err("placed frames are missing".to_string());
    }

    // Per-frame stacks when frames stand side by side, else the single stack.
    let mut stacks: Vec<(Vec<&DeclaredRow>, Vec<&OwnedShape>, Rect)> = Vec::new();
    if !native_rows.frames.is_empty() {
        let placed_frames: HashSet<&str> =
            native_rows.frames.iter().map(|f| f.name.as_str()).collect();
        for r in &native_rows.rows {
            if !declared_frames.contains(r.frame.as_str()) {
                return Err(format!(
                    "placed row {} names unknown frame {}",
                    quoted(&r.name),
                    quoted(&r.frame),
                ));
            }
            if let Some(&expected) = declared_row_frame.get(&r.name)
                && expected != r.frame
            {
                return Err(format!(
                    "placed row {} is in frame {}, not declared frame {}",
                    quoted(&r.name),
                    quoted(&r.frame),
                    quoted(expected),
                ));
            }
            if !placed_frames.contains(r.frame.as_str()) {
                return Err(format!(
                    "placed row {} names missing placed frame {}",
                    quoted(&r.name),
                    quoted(&r.frame),
                ));
            }
        }
        for frame in &native_rows.frames {
            let frame_set: HashSet<(&str, Rect, &str)> = frame
                .shapes
                .iter()
                .map(|s| {
                    (
                        s.layer.as_str(),
                        rect_of(s.rect.as_option()),
                        s.net.as_str(),
                    )
                })
                .collect();
            let mut cells: Vec<&DeclaredRow> = Vec::new();
            for r in native_rows.rows.iter().filter(|r| r.frame == frame.name) {
                let d = declared
                    .get(&r.name)
                    .ok_or_else(|| format!("placed row {} has no declaration", quoted(&r.name)))?;
                if cell_row(d).is_some() {
                    cells.push(d);
                }
            }
            let own: Vec<&OwnedShape> = rows_only
                .iter()
                .copied()
                .filter(|s| frame_set.contains(&(s.layer.as_str(), s.rect, s.net.as_str())))
                .collect();
            stacks.push((cells, own, rect_of(frame.envelope.as_option())));
        }
    } else {
        for r in &native_rows.rows {
            if !r.frame.is_empty() {
                return Err(format!(
                    "placed row {} names unknown frame {}",
                    quoted(&r.name),
                    quoted(&r.frame),
                ));
            }
        }
        if let Some(bbox) = Rect::bounding(row_shapes.iter().map(|(_, r, _)| *r)) {
            let mut cells: Vec<&DeclaredRow> = Vec::new();
            for r in &native_rows.rows {
                let d = declared
                    .get(&r.name)
                    .ok_or_else(|| format!("placed row {} has no declaration", quoted(&r.name)))?;
                if cell_row(d).is_some() {
                    cells.push(d);
                }
            }
            stacks.push((cells, rows_only, bbox));
        }
    }

    for (declared_cells, own, bbox) in &stacks {
        let parsed: Vec<(Option<rows::declarations::Transistors>, String)> = declared_cells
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
            .collect();
        let cells: Vec<techniques::Row<'_>> = parsed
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
        let mut words = |k: usize| -> Result<String, String> { Ok(parsed[k].1.clone()) };
        let read = |nets: (bool, bool, bool)| -> Vec<techniques::Shape<'_>> {
            own.iter()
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
        let naming = techniques::Naming::default();
        let shapes = read((true, true, false));
        problems.extend(
            techniques::undummied(&shapes, bbox, &cells, &mosfets, naming, &mut words)
                .map_err(|e| format!("undummied: {e:?}"))?,
        );
        let shapes = read((true, false, true));
        problems.extend(
            techniques::unbutted(&shapes, bbox, &cells, &mosfets, naming, &mut words)
                .map_err(|e| format!("unbutted: {e:?}"))?,
        );
        let present: Vec<String> = own
            .iter()
            .map(|s| {
                if s.layer == "diff" && !s.net.is_empty() {
                    "\u{1}".to_string()
                } else {
                    String::new()
                }
            })
            .collect();
        let sharing: Vec<techniques::Shape<'_>> = own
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
        let stack_class = cells
            .iter()
            .filter_map(|row| row.transistors.as_ref())
            .flat_map(|t| t.left.iter().chain(t.right.iter().flatten()))
            .find_map(|name| {
                mosfets
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, m)| m.device_class.as_str())
            })
            .filter(|cls| !cls.is_empty());
        let figures = || -> Result<(i64, i64), String> {
            let view = match stack_class {
                Some(cls) if tech.draws_mos_class(cls) => {
                    Some(tech.of_class(cls).map_err(|e| e.to_string())?)
                }
                _ => None,
            };
            let tech = view.as_ref().unwrap_or(tech);
            let width = tech.width("poly").map_err(|e| e.to_string())?;
            let end = devices::mos::dimensions(tech, LeastRows::default(), width)
                .map_err(|e| e.to_string())?
                .end;
            let space = tech
                .space("poly", Some("diff"))
                .map_err(|e| e.to_string())?;
            Ok((end, space))
        };
        problems.extend(
            techniques::unmarked_sharing(
                &sharing, bbox, &cells, &mosfets, naming, figures, &mut words,
            )
            .map_err(|e| format!("unmarked_sharing: {e:?}"))?,
        );
    }

    if !rows_placed.rings.is_empty() {
        let given: Vec<Metal<'_>> = cell_shapes
            .iter()
            .filter(|s| ["tap", "m1", "pplus", "nplus", "nwell"].contains(&s.layer.as_str()))
            .map(|s| Metal {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
                relaxed_strip: false,
                layer_read: true,
                net_read: true,
            })
            .collect();
        let rings: Vec<techniques::rings::Ring<'_>> = rows_placed
            .rings
            .iter()
            .map(|g| techniques::rings::Ring {
                name: &g.name,
                net: &g.net,
                kind: &g.kind,
                taps: vec![&g.top, &g.bottom],
                rows: g.rows.iter().map(String::as_str).collect(),
                columns: vec![rect_of(g.left.as_option()), rect_of(g.right.as_option())],
            })
            .collect();
        if native_rows.rows.len() != rows_placed.placed_rows.len() {
            return Err(format!(
                "placed_rows length ({}) does not match rows length ({})",
                rows_placed.placed_rows.len(),
                native_rows.rows.len(),
            ));
        }
        let mut ring_rows: Vec<techniques::rings::Row<'_>> = Vec::new();
        for (r, extra) in native_rows.rows.iter().zip(&rows_placed.placed_rows) {
            let d = declared
                .get(&r.name)
                .ok_or_else(|| format!("placed row {} has no declaration", quoted(&r.name)))?;
            ring_rows.push(techniques::rings::Row {
                name: &r.name,
                active: rect_of(extra.active.as_option()),
                transistors: matches!(d.row.as_ref(), Some(declared_row::Row::Transistors(_))),
            });
        }
        let mut shown = |name: &str| -> Result<String, String> { Ok(quoted(name)) };
        problems.extend(
            techniques::rings::unringed(&given, &ring_rows, &rings, &mut shown)
                .map_err(|e| format!("unringed: {e:?}"))?,
        );
    }

    let spacing_shapes: Vec<spacing::Shape<'_>> = cell_shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    for problem in connectivity::check(&spacing_shapes, tech, &[]).map_err(|e| e.to_string())? {
        if problem.kind == "short" {
            problems.push(problem.message);
        }
    }
    // The MOSFET markers' bands against what they cover and what stands
    // beside them, as `finish` checks them.
    problems.extend(mos_markers::problems(tech, &spacing_shapes).map_err(|e| e.to_string())?);

    let contacts: Vec<Rect> = native_rows
        .rows
        .iter()
        .flat_map(|r| r.contacts.iter())
        .map(|c| rect_of(c.region.as_option()))
        .collect();
    let least = i128::from(tech.area("m1").map_err(|e| e.to_string())?);
    for (net, piece) in m1_pieces(&cell_shapes) {
        let area = union_area(&piece).ok_or_else(|| "m1 area overflow".to_string())?;
        if area < least
            && !piece.iter().any(|r| contacts.iter().any(|c| r.overlaps(c)))
            && let Some(bbox) = Rect::bounding(piece)
        {
            problems.push(format!(
                "m1 of {net} at {bbox} is below m1's least area and is no contact's"
            ));
        }
    }

    Ok(problems)
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let args = match parse_args(&argv) {
        Ok(args) => args,
        Err(words) => {
            eprintln!("check_placed_rows: {words}");
            return ExitCode::from(2);
        }
    };
    let placed: Placed = match decoded(args.placed.as_deref().unwrap_or_default()) {
        Ok(placed) => placed,
        Err(words) => {
            eprintln!("check_placed_rows: {words}");
            return ExitCode::from(1);
        }
    };
    let declarations: Declarations = match decoded(args.declarations.as_deref().unwrap_or_default())
    {
        Ok(declarations) => declarations,
        Err(words) => {
            eprintln!("check_placed_rows: {words}");
            return ExitCode::from(1);
        }
    };
    let package: Package = match decoded(args.circuit.as_deref().unwrap_or_default()) {
        Ok(package) => package,
        Err(words) => {
            eprintln!("check_placed_rows: {words}");
            return ExitCode::from(1);
        }
    };
    let pdk: Pdk = match decoded(args.pdk_descriptor.as_deref().unwrap_or_default()) {
        Ok(pdk) => pdk,
        Err(words) => {
            eprintln!("check_placed_rows: {words}");
            return ExitCode::from(1);
        }
    };
    let tech = match Tech::new(pdk) {
        Ok(tech) => tech,
        Err(error) => {
            eprintln!("check_placed_rows: {error}");
            return ExitCode::from(1);
        }
    };
    let problems = match check(&placed, &declarations, &package, &tech) {
        Ok(problems) => problems,
        Err(words) => {
            eprintln!("check_placed_rows: {words}");
            return ExitCode::from(1);
        }
    };
    let mut rendered = problems.join("\n");
    if !rendered.is_empty() {
        rendered.push('\n');
    }
    if let Some(output) = args.output.as_deref() {
        if let Err(error) = std::fs::write(std::path::Path::new(output), rendered) {
            eprintln!("check_placed_rows: {}: {error}", output.to_string_lossy());
            return ExitCode::from(1);
        }
    } else {
        print!("{rendered}");
    }
    ExitCode::SUCCESS
}
