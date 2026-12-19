// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reads a `ledare.draw.Placed` drawing and runs one of three modes:
//! - `--records=<path>`: writes its row finishing records via
//!   `draw_finishing::row_records` without running `finish`'s checks;
//! - `--connectivity`: checks only connectivity (`connectivity::check`,
//!   `connectivity::floating`, `connectivity::notch_sites` and placed blocks'
//!   outside-tied n-wells) on the flattened cell without modifying or writing
//!   anything;
//! - finishing mode (`--gds`, `--cells`, `--drawing`, `--drawn-circuit`,
//!   `--circuit`): validates `fill_exclusions` via
//!   `draw_lowering::applied::said`, and finishes through
//!   `draw_finishing::checked` without rerunning row placement or routing
//!   lowering (proposals/done/layout_in_rust.md, step 17).
//!
//! Test-only binary for sign-off fixtures that place rows via
//! `stick_declarations` -> `place_rows` -> `draw --placed`, and either read
//! the cell's row records (`--records`), check connectivity alone
//! (`--connectivity`), or edit the placed drawing with hand-drawn wires, pins,
//! statements or child placements before finishing it through the drawing
//! program's own `draw_finishing` crate.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{Geometry, Rect as RectMessage};
use circuit_rust_proto::ledare::Package;
use draw_inputs::{Failure, Inputs, Source, children_of, decoded};
use draw_placed_rust_proto::ledare::draw::Placed;
use draw_rows::row_cells::{OwnAxis, RowCell};
use draw_rows::{Drawing, Object, key_of};
use draw_state::{Edge, Held, Native, Record, Statements};
use expansion_rust_proto::ledare::stick::{Expanded, FillExclusion as ExpandedFillExclusion};
use geometry::{Rect, Transform};
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::Declarations;
use tech::Tech;

/// Output flags written from `Checked.written.files` in finishing mode, in the
/// order `draw` writes them.
const OUTPUTS: [&str; 5] = [
    "--gds",
    "--cells",
    "--drawing",
    "--drawn-circuit",
    "--circuit",
];

#[derive(Default)]
struct Args {
    placed: Option<OsString>,
    circuit_in: Option<OsString>,
    pdk_descriptor: Option<OsString>,
    declarations: Option<OsString>,
    records: Option<OsString>,
    connectivity: bool,
    child_cells: Vec<OsString>,
    outputs: HashMap<String, OsString>,
}

fn parse_args(argv: &[OsString]) -> Result<Args, String> {
    let mut args = Args::default();
    let mut index = 0;
    while index < argv.len() {
        let raw = argv[index].as_bytes();
        if raw == b"--connectivity" {
            args.connectivity = true;
            index += 1;
            continue;
        }
        let (flag_bytes, value) = match raw.iter().position(|&b| b == b'=') {
            Some(at) => (
                &raw[..at],
                OsString::from(OsStr::from_bytes(&raw[at + 1..])),
            ),
            None => {
                if index + 1 >= argv.len() || argv[index + 1].as_bytes().starts_with(b"--") {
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
            "--circuit-in" => args.circuit_in = Some(value),
            "--pdk-descriptor" => args.pdk_descriptor = Some(value),
            "--declarations" => args.declarations = Some(value),
            "--records" => args.records = Some(value),
            "--connectivity" => return Err("--connectivity takes no value".to_string()),
            "--child-cells" => args.child_cells.push(value),
            other if OUTPUTS.contains(&other) => {
                args.outputs.insert(other.to_string(), value);
            }
            other => return Err(format!("unknown flag {other}")),
        }
    }
    if args.placed.is_none() {
        return Err("missing required flag --placed".to_string());
    }
    if args.circuit_in.is_none() {
        return Err("missing required flag --circuit-in".to_string());
    }
    if args.pdk_descriptor.is_none() {
        return Err("missing required flag --pdk-descriptor".to_string());
    }
    if args.records.is_some() {
        if args.connectivity || !args.outputs.is_empty() || !args.child_cells.is_empty() {
            return Err(
                "--records cannot be combined with --connectivity or finishing flags".to_string(),
            );
        }
    } else if args.connectivity {
        if !args.outputs.is_empty() {
            return Err(
                "--connectivity cannot be combined with finishing output flags".to_string(),
            );
        }
    } else if args.outputs.is_empty() {
        return Err(
            "missing required mode or output flag (--records, --connectivity, or one of --gds, --cells, --drawing, --drawn-circuit, --circuit)"
                .to_string(),
        );
    }
    Ok(args)
}

fn empty_parameters() -> DynamicMessage {
    let set = FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("empty.proto".to_string()),
            package: Some("ledare".to_string()),
            syntax: Some("proto3".to_string()),
            message_type: vec![DescriptorProto {
                name: Some("NoParameters".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let pool = DescriptorPool::new(set).expect("empty descriptor pool");
    DynamicMessage::new_by_name(Arc::new(pool), "ledare.NoParameters")
        .expect("empty parameters message")
}

fn rect_of(rect: Option<&RectMessage>) -> Rect {
    match rect {
        Some(r) => Rect::new(r.x0, r.y0, r.x1, r.y1),
        None => Rect::new(0, 0, 0, 0),
    }
}

fn usize_of(value: i64, field: &str) -> Result<usize, String> {
    usize::try_from(value).map_err(|_| format!("{field}: negative value {value}"))
}

fn held<M: Message>(messages: Vec<M>) -> Vec<Held<Object, M>> {
    messages
        .into_iter()
        .map(|message| Held::new(Object::Message, message.encode_to_vec()))
        .collect()
}

fn statements_of(
    messages: Vec<statements_rust_proto::ledare::Statement>,
) -> Result<Statements<Object>, String> {
    let mut out = Statements::default();
    for message in &messages {
        let stated = statements::from_message(message)?;
        let key = key_of(&stated);
        out.push(Record {
            object: Object::Stated(stated),
            key,
        });
    }
    Ok(out)
}

fn drawing_of(placed: Placed, declarations: Option<Declarations>) -> Result<Drawing, String> {
    let mut drawing = Drawing {
        statements: statements_of(placed.stated)?,
        orders: statements_of(placed.orders_found)?,
        cell: placed.cell.into_option().unwrap_or_default(),
        choices: placed
            .choices
            .into_iter()
            .map(|c| c.encode_to_vec())
            .collect(),
        fill_exclusions: placed
            .fill_exclusions
            .into_iter()
            .map(|f| draw_rows::FillExclusion {
                members: f.members,
                rows: f.rows,
                why: f.why,
            })
            .collect(),
        // Its rows stand unrouted, as its fixtures draw them.
        unrouted: true,
        ..Default::default()
    };

    for edge in placed.abutting {
        let parsed = Edge::named(&edge).ok_or_else(|| format!("unknown edge {edge:?}"))?;
        drawing.own.abutting.insert(parsed);
    }
    for count in placed.positions {
        drawing.own.positions.insert(count.name, count.count);
    }
    for count in placed.drawn {
        drawing.own.drawn.insert(count.name, count.count);
    }
    drawing.own.lowerings = u64::try_from(placed.lowerings)
        .map_err(|_| format!("lowerings: negative value {}", placed.lowerings))?;
    for kept in placed.cuts_kept {
        drawing.own.cuts_kept.insert(kept.choice, kept.why);
    }
    drawing.own.vias_found = placed.vias_found.into_iter().collect();
    drawing.own.named_cuts = placed
        .named_cuts
        .into_iter()
        .map(|m| Object::Lowered(m.encode_to_vec()))
        .collect();
    drawing.own.single_vias = placed
        .single_vias
        .into_iter()
        .map(|m| Object::Lowered(m.encode_to_vec()))
        .collect();
    drawing.own.to_edges = placed
        .to_edges
        .into_iter()
        .map(|m| Object::Lowered(m.encode_to_vec()))
        .collect();
    drawing.own.meeting = placed
        .meeting
        .into_iter()
        .map(|m| Object::Lowered(m.encode_to_vec()))
        .collect();
    drawing.own.reserved_pads = placed
        .reserved_pads
        .iter()
        .map(|r| rect_of(Some(r)))
        .collect();

    if let Some(rows_placed) = placed.rows.into_option() {
        let raw = declarations.ok_or_else(|| {
            "--placed has rows set, so --declarations is required to read its records or finish it"
                .to_string()
        })?;
        let normalized = rows::from_message::declared(&raw)
            .map_err(|failure| format!("invalid --declarations: {failure:?}"))?;
        drawing.rows.native = Some(Native {
            rows: Object::Rows(Box::new(normalized)),
            placed: Some(rows_placed.encode_to_vec().into()),
        });
    }
    match placed.native_at.as_slice() {
        [] => {}
        [a, b, c] => {
            drawing.rows.native_at = [
                usize_of(*a, "native_at")?,
                usize_of(*b, "native_at")?,
                usize_of(*c, "native_at")?,
            ];
        }
        other => {
            return Err(format!(
                "native_at: expected 0 or 3 values, got {}",
                other.len()
            ));
        }
    }
    drawing.rows.before_rows = placed
        .before_rows
        .into_iter()
        .map(|v| usize_of(v, "before_rows"))
        .collect::<Result<_, _>>()?;
    drawing.rows.after_rows = placed
        .after_rows
        .into_iter()
        .map(|v| usize_of(v, "after_rows"))
        .collect::<Result<_, _>>()?;
    drawing.rows.descriptions = placed.descriptions;
    drawing.rows.dummies = held(placed.dummies);
    drawing.rows.libraries = held(placed.libraries);
    drawing.rows.modules = held(placed.modules);
    drawing.rows.subcells = held(placed.subcells);
    drawing.rows.meets = held(placed.meets);
    drawing.rows.fill_groups = held(placed.fill_groups);
    drawing.rows.gap_sources = (
        placed
            .frame_gap_sources
            .into_iter()
            .map(|s| s.sources)
            .collect(),
        placed.gap_sources,
    );

    let placement_index: HashMap<String, usize> = drawing
        .cell
        .placements
        .iter()
        .enumerate()
        .map(|(at, p)| (p.name.clone(), at))
        .collect();
    for instance in placed.instances {
        let name = instance.name.clone();
        let object = match placement_index.get(&name) {
            Some(&at) => Object::Instance(at),
            None => Object::Flattened(Box::new(instance)),
        };
        drawing.rows.instances.insert(name, object);
    }
    drawing.rows.row_cells = placed
        .row_cells
        .into_iter()
        .map(|rc| {
            // Its own axis is the strips', which a placed drawing has
            // written already, and `finish` reads none.
            Object::RowCell(Box::new(RowCell {
                name: rc.name,
                row: rc.row,
                shapes: rc.shapes,
                bbox: rect_of(rc.bbox.as_option()),
                own_axis: OwnAxis::Block,
            }))
        })
        .collect();

    Ok(drawing)
}

fn collect_placed_blocks<'t>(
    tree: &'t cell_tree::Tree,
    at: usize,
    name: &str,
    transform: Transform,
    out: &mut Vec<(String, &'t cell_tree::Tree, usize, Transform)>,
) -> Result<(), Failure> {
    if tree.geometry(at).subcell {
        for child in &tree.cells()[at].instances {
            let next = child.transform.checked_then(&transform).ok_or_else(|| {
                Failure::Refused(
                    "a coordinate past the 64 bits that a Rect or a Transform holds".to_string(),
                )
            })?;
            collect_placed_blocks(tree, child.cell, &child.name, next, out)?;
        }
    } else {
        out.push((name.to_string(), tree, at, transform));
    }
    Ok(())
}

fn load_connectivity_children(
    specs: &[OsString],
) -> Result<HashMap<String, (Vec<u8>, cell_tree::Tree)>, Failure> {
    let mut loaded: HashMap<String, (Vec<u8>, cell_tree::Tree)> = HashMap::new();
    for spec in specs {
        let raw = spec.as_bytes();
        let Some(bar) = raw.iter().position(|&b| b == b'|') else {
            return Err(Failure::Unread(format!(
                "--child-cells={}: expected <target>|<path>",
                spec.to_string_lossy()
            )));
        };
        let path = OsStr::from_bytes(&raw[bar + 1..]);
        let bytes = std::fs::read(std::path::Path::new(path))
            .map_err(|error| Failure::Unread(format!("{}: {error}", path.to_string_lossy())))?;
        let tree = cell_tree::Tree::read(bytes.clone())
            .map_err(|refusal| Failure::Unread(format!("{}: {refusal}", path.to_string_lossy())))?;
        let top = tree.library().top.clone();
        if let Some((existing, _)) = loaded.get(&top) {
            if *existing != bytes {
                return Err(Failure::Refused(format!(
                    "two different --child-cells libraries are named {top}"
                )));
            }
        } else {
            loaded.insert(top, (bytes, tree));
        }
    }
    Ok(loaded)
}

fn check_connectivity(
    geometry: &Geometry,
    package: &Package,
    tech: &Tech,
    child_specs: &[OsString],
) -> Result<(String, Vec<String>), Failure> {
    let module = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| Failure::Unread(format!("the circuit has no module {}", package.top)))?;
    let pdk = &tech.pdk().name;
    let modules: HashMap<&str, &str> = draw_finishing::instances(module)
        .iter()
        .map(|i| (i.name.as_str(), i.module.as_str()))
        .collect();
    let child_trees = load_connectivity_children(child_specs)?;
    let subcell_part = Part::default();
    let placed: Vec<draw_finishing::Placed<'_>> = geometry
        .placements
        .iter()
        .map(|p| {
            // Transparent subcells have no schematic instance in `module`;
            // resolve them by their placed cell's name (`p.cell`) before
            // looking up a schematic instance module.
            let (target, tree) = match child_trees.get(&p.cell) {
                Some((_, tree)) if tree.geometry(0).subcell => (p.cell.as_str(), tree),
                _ => {
                    let target = modules.get(p.name.as_str()).copied().unwrap_or(&p.cell);
                    let (_, tree) = child_trees.get(target).ok_or_else(|| {
                        Failure::Refused(format!(
                            "{}: no cells of {target} are given in --child-cells",
                            p.name
                        ))
                    })?;
                    (target, tree)
                }
            };
            let child_pdk = &tree.library().pdk;
            if child_pdk != pdk {
                return Err(Failure::Refused(format!(
                    "{} ({target}): the cells given of it are drawn on {child_pdk}, not on {pdk}",
                    p.name
                )));
            }
            let part = tree.geometry(0).subcell.then_some(&subcell_part);
            Ok(draw_finishing::Placed {
                name: p.name.clone(),
                transform: draw_finishing::transform_of(p),
                tree,
                part,
            })
        })
        .collect::<Result<_, Failure>>()?;
    let blocks = draw_finishing::cells::blocks_of(package);
    let flat = draw_finishing::cells::flattened(geometry, &placed, module, &blocks, false)
        .map_err(|unwalked| match unwalked {
            draw_finishing::cells::Unwalked::Overflow => Failure::Refused(
                "a coordinate past the 64 bits that a Rect or a Transform holds".to_string(),
            ),
            draw_finishing::cells::Unwalked::Recursion => {
                Failure::Refused("maximum recursion depth exceeded".to_string())
            }
            draw_finishing::cells::Unwalked::NoInstance(words) => Failure::Refused(words),
        })?;
    let shapes: Vec<spacing::Shape<'_>> = flat
        .shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let own_pins: Vec<(String, Rect, String)> = geometry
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
    let placed_pins: Vec<connectivity::PlacedPin<'_>> = flat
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
    let mut problems: Vec<String> = connectivity::check(&shapes, tech, &[])
        .map_err(|error| Failure::Refused(error.to_string()))?
        .into_iter()
        .map(|p| p.message)
        .collect();
    problems.extend(
        connectivity::floating(&shapes, tech, &pins, &placed_pins)
            .map_err(|error| Failure::Refused(error.to_string()))?
            .into_iter()
            .map(|p| p.message),
    );
    let sites = connectivity::notch_sites::<std::convert::Infallible>(&shapes, tech, None)
        .map_err(|refusal| match refusal {
            connectivity::Refusal::Rules(error) => Failure::Refused(error.to_string()),
            connectivity::Refusal::Grown => Failure::Refused(
                "a coordinate past the 64 bits that a Rect or a Transform holds".to_string(),
            ),
            connectivity::Refusal::Emptied(empty) => Failure::Refused(empty.to_string()),
            connectivity::Refusal::Edge(value) => Failure::Refused(format!(
                "{value}: an edge past the 64 bits that a Rect holds"
            )),
            connectivity::Refusal::KLayout(words) => Failure::Refused(words),
            connectivity::Refusal::Asked(never) => match never {},
        })?;
    problems.extend(sites.into_iter().map(|s| s.problem.message));
    let mut well_by_rect: HashMap<Rect, String> = HashMap::new();
    for (k, net) in connectivity::well_nets(&shapes) {
        well_by_rect.insert(shapes[k].rect, net.to_string());
    }
    let mut placed_blocks = Vec::new();
    for p in &placed {
        collect_placed_blocks(p.tree, 0, &p.name, p.transform, &mut placed_blocks)?;
    }
    for (name, tree, at, transform) in placed_blocks {
        for item in tree.flat(at) {
            let item = item.map_err(|_| {
                Failure::Refused(
                    "a coordinate past the 64 bits that a Rect or a Transform holds".to_string(),
                )
            })?;
            let message = item.message(tree);
            if message.layer != connectivity::NWELL || !message.net.is_empty() {
                continue;
            }
            let rect = transform.checked_rect(&item.rect).ok_or_else(|| {
                Failure::Refused(
                    "a coordinate past the 64 bits that a Rect or a Transform holds".to_string(),
                )
            })?;
            if let Some(tied) = well_by_rect.get(&rect) {
                let path = draw_finishing::cells::within(&name, &item.path);
                problems.push(format!(
                    "{path}'s n-well at {rect} is tied to {tied} by taps outside its block alone: \
                     a placed block ties its n-wells with taps of its own, whose net they carry"
                ));
            }
        }
    }
    Ok((module.name.clone(), problems))
}

fn print_failure(failure: Failure) -> ExitCode {
    match failure {
        Failure::Exit(words) | Failure::Refused(words) => eprintln!("{words}"),
        Failure::Unread(words) => eprintln!("finish_placed: {words}"),
        Failure::Raised(raised) => eprintln!("finish_placed: {}", raised.said()),
    }
    ExitCode::from(1)
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let args = match parse_args(&argv) {
        Ok(args) => args,
        Err(words) => {
            eprintln!("finish_placed: {words}");
            return ExitCode::from(2);
        }
    };

    let placed: Placed = match decoded(args.placed.as_deref().unwrap_or_default()) {
        Ok(placed) => placed,
        Err(failure) => return print_failure(failure),
    };
    let package: Package = match decoded(args.circuit_in.as_deref().unwrap_or_default()) {
        Ok(package) => package,
        Err(failure) => return print_failure(failure),
    };
    let pdk: Pdk = match decoded(args.pdk_descriptor.as_deref().unwrap_or_default()) {
        Ok(pdk) => pdk,
        Err(failure) => return print_failure(failure),
    };
    let declarations: Option<Declarations> = match args.declarations.as_deref() {
        Some(path) => match decoded(path) {
            Ok(declarations) => Some(declarations),
            Err(failure) => return print_failure(failure),
        },
        None => None,
    };
    let tech = match Tech::new(pdk) {
        Ok(tech) => tech,
        Err(error) => {
            eprintln!("finish_placed: {error}");
            return ExitCode::from(1);
        }
    };

    if args.connectivity {
        let geometry = placed.cell.into_option().unwrap_or_default();
        return match check_connectivity(&geometry, &package, &tech, &args.child_cells) {
            Ok((_, problems)) if problems.is_empty() => ExitCode::SUCCESS,
            Ok((name, problems)) => {
                eprintln!("{name}:\n  {}", problems.join("\n  "));
                ExitCode::from(1)
            }
            Err(failure) => print_failure(failure),
        };
    }

    let children = match children_of(&args.child_cells) {
        Ok(children) => children,
        Err(failure) => return print_failure(failure),
    };

    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::new()),
        part: None,
        message: "ledare.NoParameters".to_string(),
        parameters: empty_parameters(),
        tech,
        package,
        bindings: None,
        children,
        subcells: Vec::new(),
        declarations: Declarations::default(),
        statements: Default::default(),
    };

    let mut drawing = match drawing_of(placed, declarations) {
        Ok(drawing) => drawing,
        Err(words) => {
            eprintln!("finish_placed: {words}");
            return ExitCode::from(1);
        }
    };

    if let Some(path) = args.records.as_deref() {
        if let Err(failure) = draw_finishing::row_records(&mut drawing, &inputs) {
            return print_failure(failure);
        }
        let records = Geometry {
            guard_rings: drawing.cell.guard_rings,
            tap_rows: drawing.cell.tap_rows,
            transistor_rows: drawing.cell.transistor_rows,
            ..Default::default()
        };
        if let Err(error) = std::fs::write(std::path::Path::new(path), records.encode_to_vec()) {
            eprintln!("finish_placed: {}: {error}", path.to_string_lossy());
            return ExitCode::from(1);
        }
        return ExitCode::SUCCESS;
    }

    let fill_exclusions = std::mem::take(&mut drawing.fill_exclusions);
    if !fill_exclusions.is_empty() {
        let expanded = Expanded {
            fill_exclusions: fill_exclusions
                .into_iter()
                .map(|f| ExpandedFillExclusion {
                    members: f.members,
                    rows: f.rows,
                    why: f.why,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let said = draw_lowering::Said {
            block: "",
            name: "",
            path: OsStr::new(""),
            script: false,
        };
        // `draw_lowering::applied::said` delegates to `applied::cells`, which
        // reads `drawing.rows.native` even when `expanded` carries only
        // `fill_exclusions`. Supply an empty placeholder for rowless cells so
        // production `applied.rs` stays untouched, and restore `None` before
        // `draw_finishing::checked` so finishing still treats the cell as
        // rowless.
        let added_empty_rows = drawing.rows.native.is_none();
        if added_empty_rows {
            drawing.rows.native = Some(Native {
                rows: Object::Message,
                placed: None,
            });
        }
        let validated = draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said);
        if added_empty_rows {
            drawing.rows.native = None;
        }
        if let Err(refusal) = validated {
            return print_failure(refusal.failure);
        }
    }

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    if let Some(failure) = failure {
        return print_failure(failure);
    }
    if let Some(words) = checked.refusal {
        eprintln!("{words}");
        return ExitCode::from(1);
    }
    if let Some(written) = checked.written {
        for (flag, bytes) in &written.files {
            if let Some(path) = args.outputs.get(*flag)
                && let Err(error) = std::fs::write(std::path::Path::new(path), bytes)
            {
                eprintln!("finish_placed: {}: {error}", path.to_string_lossy());
                return ExitCode::from(1);
            }
        }
        if let Some(failure) = written.failure {
            return print_failure(failure);
        }
    }
    ExitCode::SUCCESS
}
