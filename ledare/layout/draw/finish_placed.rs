//! Reads a `ledare.draw.Placed` drawing and either writes its row finishing
//! records (`--records`, via `draw_finishing::row_records`) without running
//! `finish`'s checks, or expands its `open_layers` statements
//! (`draw_lowering::applied::open_layers`) and finishes it through
//! `draw_finishing::checked`
//! (`--gds`, `--cells`, `--drawing`, `--drawn-circuit`, `--circuit`) without
//! rerunning row placement or routing lowering
//! (proposals/layout_in_rust.md, step 17).
//!
//! Test-only binary for sign-off fixtures that place rows via
//! `stick_declarations` -> `place_rows` -> `draw --placed`, and either read
//! the cell's row records (`--records`) or edit the placed drawing with
//! hand-drawn wires, pins, statements or child placements before finishing it
//! through the drawing program's own `draw_finishing` crate.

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
use draw_rows::row_cells::RowCell;
use draw_rows::{Drawing, Object, key_of};
use draw_state::{Edge, Held, Native, Record, Statements};
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::Declarations;
use python_text::printed_os;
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
    child_cells: Vec<OsString>,
    outputs: HashMap<String, OsString>,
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
                if index + 1 >= argv.len() || argv[index + 1].as_bytes().starts_with(b"--") {
                    return Err(format!("missing value for {}", printed_os(&argv[index])));
                }
                index += 1;
                (raw, argv[index].clone())
            }
        };
        index += 1;
        let flag = std::str::from_utf8(flag_bytes)
            .map_err(|_| format!("unknown flag {}", printed_os(OsStr::from_bytes(flag_bytes))))?;
        match flag {
            "--placed" => args.placed = Some(value),
            "--circuit-in" => args.circuit_in = Some(value),
            "--pdk-descriptor" => args.pdk_descriptor = Some(value),
            "--declarations" => args.declarations = Some(value),
            "--records" => args.records = Some(value),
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
        if !args.outputs.is_empty() || !args.child_cells.is_empty() {
            return Err("--records cannot be combined with finishing flags".to_string());
        }
    } else if args.outputs.is_empty() {
        return Err(
            "missing required output flag (--records or one of --gds, --cells, --drawing, --drawn-circuit, --circuit)"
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
            .map(|f| (f.members, f.why))
            .collect(),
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
            Object::RowCell(Box::new(RowCell {
                name: rc.name,
                row: rc.row,
                shapes: rc.shapes,
                bbox: rect_of(rc.bbox.as_option()),
            }))
        })
        .collect();

    Ok(drawing)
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
    let children = match children_of(&args.child_cells) {
        Ok(children) => children,
        Err(failure) => return print_failure(failure),
    };
    let tech = match Tech::new(pdk) {
        Ok(tech) => tech,
        Err(error) => {
            eprintln!("finish_placed: {error}");
            return ExitCode::from(1);
        }
    };

    let mut drawing = match drawing_of(placed, declarations) {
        Ok(drawing) => drawing,
        Err(words) => {
            eprintln!("finish_placed: {words}");
            return ExitCode::from(1);
        }
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::new()),
        part: None,
        message: "ledare.NoParameters".to_string(),
        parameters: empty_parameters(),
        tech,
        package,
        children,
        subcells: Vec::new(),
        declarations: Declarations::default(),
        statements: Default::default(),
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
        if let Err(error) = std::fs::write(python_text::path(path), records.encode_to_vec()) {
            eprintln!("finish_placed: {}: {error}", printed_os(path));
            return ExitCode::from(1);
        }
        return ExitCode::SUCCESS;
    }

    let open_layers = std::mem::take(&mut drawing.cell.open_layers);
    for statement in &open_layers {
        if let Err(failure) = draw_lowering::applied::open_layers(
            &mut drawing,
            &inputs,
            &statement.layers,
            &statement.why,
        ) {
            return print_failure(failure);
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
                && let Err(error) = std::fs::write(python_text::path(path), bytes)
            {
                eprintln!("finish_placed: {}: {error}", printed_os(path));
                return ExitCode::from(1);
            }
        }
        if let Some(failure) = written.failure {
            return print_failure(failure);
        }
    }
    ExitCode::SUCCESS
}
