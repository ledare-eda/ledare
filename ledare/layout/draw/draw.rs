// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The drawing program (proposals/done/layout_in_rust.md, step 6): what
//! stick_layout.py's `draw` step does (draw_reference.py), for a diagram and
//! for a script, a block and a subcell, on the same command line, which the
//! build's drawing actions run in the Python's place since step 7b, and the
//! drawers in a tool's process since 7c, held to the Python by draw_test.
//!
//! It reads its command line, refused as `stick_layout`'s parser
//! and its `run` refused it (`draw_arguments`), then each input, in the
//! Python's order and words (`draw_inputs`), the children's cells as trees
//! (`cell_tree`) kept as `ChildCells` kept them (`child_cells`); and it
//! places the rows on step 5's state, as the Python's step placed them in
//! its `Layout`, and checks them against the rows that the build placed
//! (`draw_rows`), the cells that its rows of cells place among them; and
//! it lowers the expansion's graph on them as the Python drawing's `draw` lowered
//! it, each request handed to the lowering's program, found in its
//! runfiles, as Python's lowered.py hands it (`draw_lowering`); then it
//! applies what the lowering drew to step 5's state, as `Layout.apply`
//! applies it, and does what the expansion says of the drawn cell and of
//! its rows of cells (`draw_lowering::applied`); then it runs `finish`,
//! refusing the layout in `finish`'s words where a check finds a problem,
//! and else writing its records into the cell, its subcells flattened into
//! it (`draw_finishing`). Then it writes the files that `generate.write`
//! writes of the cell, the GDS first (`draw_finishing`'s `files`); what
//! its lowering chose, in the diagram's names (`--choices`,
//! `draw_choices`); and, of the block's own layout, what the lowering drew
//! and the rows that it drew on (`--drawn`, `--lowered-rows`).
//!
//! Four flags of its own write what it holds, which draw_test.py holds to
//! the Python's (draw_compare.py) on the same command line:
//! `--read=<path>` what it read (read.proto), after which it stops, as the
//! reading's comparison stops the Python where it would place the rows;
//! `--placed=<path>` the drawing's state once its rows are placed
//! (placed.proto); `--lowered=<path>` the drawing's state once what its
//! lowering drew is applied and the expansion's sayings done (placed.proto
//! too), where the comparison stops the Python as it would finish the
//! cell, or, where `apply` failed, the state that its steps before the
//! failing one wrote; and `--checked=<path>` the state once `finish` ran,
//! its checks and, where they passed, its records, with what each check
//! found and the refusal's words, where the comparison stops the Python
//! before it writes its files.
//!
//! `--placed-again=<path>`, which a drawer in a tool's or a test's process
//! gives and no build line does, writes the request that placed the rows
//! that the drawing drew on again, the last that it sent, where its
//! lowering placed them again (placement.proto's `PlaceRequest`), once
//! what the lowering drew is applied; nothing where none did. The drawer
//! places it again through the rows' placement and holds the rows that the
//! program drew on (`--lowered-rows`) to what it places, whole
//! (ledare/layout/drawers/diagram_drawer.py, `read_drawn`).
//!
//! A failure is printed as `stick_layout` printed it, exit status 1: a
//! `SystemExit`'s words alone; a ValueError or a LayoutError after the
//! banner that names the block, its PDK and what it can't be drawn from;
//! and an error that the Python didn't catch, which ended it in a
//! traceback, as the input that failed, the error's class and its words.
//! A command line that stick_arguments refuses exits 2, after its usage. Given
//! `--failure=<path>`, which a caller in a tool's or a test's process
//! gives and no build line does, it writes there the failure's record
//! (draw_failure.proto), of the step that failed among its parts; and
//! where `finish` refused the layout, it writes first what its lowering
//! chose and drew (`--choices`, `--drawn`), as a drawing writes them, and
//! where the choices can't be said, what it drew.
//!
//! Command-line paths are opened directly by `OsStr` without `pathlib`
//! normalization; non-UTF-8 paths are formatted with lossy U+FFFD in
//! diagnostic messages only, and non-UTF-8 data arguments (`--block`,
//! `--variant`, `--pdk`, `--pdks`, `--child-cells` target) are refused as not
//! UTF-8.

use buffa::{Message, MessageField};
use draw_arguments::Arguments;
use draw_failure_rust_proto::ledare::DrawFailure;
use draw_failure_rust_proto::ledare::draw_failure::{Kind, Stage};
use draw_inputs::{Failure, Inputs, Source};
use draw_lowering::Refusal;
use draw_placed_rust_proto::ledare::draw::{
    Checked, Count, FillExclusion, Placed, RowCell, Sources,
};
use draw_rows::row_cells::RowCell as RowCell_;
use draw_rows::{Drawing, Object};
use draw_state::Held;
use expansion_rust_proto::ledare::stick::Expanded;
use read_rust_proto::ledare::draw::{Read, read};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

/// `words` written to stderr, as they are.
fn eprint(words: &str) {
    let _ = std::io::stderr().write_all(words.as_bytes());
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let arguments = match draw_arguments::parse(&argv) {
        Ok(arguments) => arguments,
        Err(refused) => {
            eprint(&refused.words());
            return ExitCode::from(refused.status());
        }
    };
    let mut inputs = match draw_inputs::read(&arguments) {
        Ok(inputs) => inputs,
        Err(failure) => return failed(&arguments, Stage::READ, failure),
    };
    if let Some(path) = arguments.get("--read") {
        let read = match read_of(&arguments, &inputs) {
            Ok(read) => read,
            Err(failure) => return failed(&arguments, Stage::READ, failure),
        };
        return written(path, &read.encode_to_vec());
    }
    let block = arguments.printed("--block");
    let rows = arguments.get("--rows").unwrap_or_default();
    let mut drawing = match draw_rows::placed(&block, rows, &mut inputs) {
        Ok(drawing) => drawing,
        Err(failure) => return failed(&arguments, Stage::ROWS, failure),
    };
    // The requests that place the rows again, kept for `--placed-again`
    // alone, which writes the last.
    if arguments.get("--placed-again").is_some() {
        drawing.again = Some(std::cell::RefCell::default());
    }
    if let Some(path) = arguments.get("--placed") {
        return match placed_of(drawing) {
            Ok(placed) => written(path, &placed.encode_to_vec()),
            Err(error) => {
                eprintln!("draw: the drawing's state: {error}");
                ExitCode::from(1)
            }
        };
    }
    // The expansion, read once the rows are checked, as both forms read it.
    let expanded: Expanded =
        match draw_inputs::decoded(arguments.get("--expanded").unwrap_or_default()) {
            Ok(expanded) => expanded,
            Err(failure) => return failed(&arguments, Stage::READ, failure),
        };
    // The rows placed again where the routing takes none of a row's
    // contacts of a net whose pad is under its least area, as the graph
    // says (`draw_rows::untaken`).
    let graph = expanded.graph.as_option().cloned().unwrap_or_default();
    drawing = match draw_rows::untaken(&block, &mut inputs, &graph, drawing) {
        Ok(drawing) => drawing,
        Err(failure) => return failed(&arguments, Stage::ROWS, failure),
    };
    // What the step's errors name: a subcell's own drawing by its def's or
    // its function's name, else the diagram's or script's file.
    let name = inputs
        .part
        .as_ref()
        .map_or_else(|| inputs.source.name(), |part| part.name.clone());
    let said = draw_lowering::Said {
        block: &block,
        name: &name,
        path: inputs.source.path().as_os_str(),
        script: matches!(inputs.source, Source::Script(_)),
    };
    let lowered = match draw_lowering::lowered(
        &mut drawing,
        &inputs,
        &expanded,
        &said,
        &limit_flags(&arguments),
    ) {
        Ok(lowered) => lowered,
        Err(refusal) => return failed(&arguments, Stage::LOWERING, refusal),
    };
    let applied = draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    );
    if let Err(refusal) = applied {
        // The state that the steps before the failing one wrote, as the
        // Python's copy of the layout holds it when its `apply` fails.
        if let Some(path) = arguments.get("--lowered")
            && let Ok(placed) = placed_of(drawing)
        {
            written(path, &placed.encode_to_vec());
        }
        return failed(&arguments, Stage::APPLY, refusal);
    }
    if let Err(refusal) = draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said) {
        return failed(&arguments, Stage::SAID, refusal);
    }
    // Of a layout of several frames, each frame's strip of the drawn box,
    // mirrored about the frame's own axes, which the block's fill reads.
    if let Err(refusal) =
        draw_lowering::strips::strips(&mut drawing, &inputs, &expanded, &lowered.drawn, &said)
    {
        return failed(&arguments, Stage::SAID, refusal);
    }
    if let Some(path) = arguments.get("--placed-again")
        && let Some(kept) = &drawing.again
        && let Some(last) = kept.borrow().last()
    {
        let wrote = written(path, &last.encode_to_vec());
        if wrote != ExitCode::SUCCESS {
            return wrote;
        }
    }
    if let Some(path) = arguments.get("--lowered") {
        return match placed_of(drawing) {
            Ok(placed) => written(path, &placed.encode_to_vec()),
            Err(error) => {
                eprintln!("draw: the drawing's state: {error}");
                ExitCode::from(1)
            }
        };
    }
    let checked_abutment = if expanded
        .authored_interface
        .as_option()
        .is_some_and(|a| a.explicit_interface)
    {
        match draw_finishing::pre_relax_bbox(&mut drawing, &mut inputs) {
            Ok(Some(pre_bbox)) => Some(draw_authored_interface::checked_abutment_policy(
                &drawing,
                &expanded,
                &lowered.drawn,
                pre_bbox,
            )),
            Ok(None) => Some(draw_finishing::CheckedAbutment::default()),
            Err(failure) => {
                return failed(&arguments, Stage::FINISH, failure);
            }
        }
    } else {
        None
    };
    let (mut checked, failure) =
        draw_finishing::checked_with_abutment(&mut drawing, &mut inputs, checked_abutment);
    // A step's failure, of the class that the Python raised a refusal as
    // where it wasn't LayoutError itself.
    let failure = failure.map(|failure| Refusal {
        failure,
        lowering: None,
        class: checked.class,
    });
    if let Some(path) = arguments.get("--checked") {
        // The state where `finish` stopped, what each check found and the
        // step at which it stopped; then the failure of a step that failed,
        // as the program ends with it.
        let wrote = match placed_of(drawing) {
            Ok(mut placed) => {
                placed.checked = checked
                    .steps
                    .into_iter()
                    .map(|(step, problems)| Checked {
                        step: step.to_string(),
                        problems,
                        ..Default::default()
                    })
                    .collect();
                placed.refusal = checked.refusal.unwrap_or_default();
                placed.terminal = checked.terminal.to_string();
                written(path, &placed.encode_to_vec())
            }
            Err(error) => {
                eprintln!("draw: the drawing's state: {error}");
                ExitCode::from(1)
            }
        };
        return match failure {
            Some(failure) => failed(&arguments, Stage::FINISH, failure),
            None => wrote,
        };
    }
    let refused = match (failure, checked.refusal) {
        (Some(failure), _) => Some(failure),
        (None, Some(words)) => Some(Failure::Refused(words).into()),
        (None, None) => None,
    };
    if let Some(failure) = refused {
        // For a caller in a tool's or a test's process, which asks for the
        // failure's record (`--failure`), what the lowering chose and drew,
        // which it holds by now, as a drawing writes them, so that it reads
        // them of a layout that `finish` refused too; the cell, unfinished,
        // never. No build line names the record, so a build writes neither.
        if arguments.get("--failure").is_some() {
            if let Some(path) = arguments.get("--choices")
                && let Ok(text) = chosen(&inputs, &lowered.choices, &expanded, &name)
            {
                let _ = std::fs::write(Path::new(path), text.as_bytes());
            }
            drawn_for_the_record(&arguments, &inputs, &lowered.drawn);
        }
        return failed(&arguments, Stage::FINISH, failure);
    }
    // Verify every drawn continuation (`Pin.continues = true`) against its
    // offered strip before emitting outputs, even without an explicit parent
    // `interface(...)`.
    if let Err(words) =
        draw_authored_interface::verify_drawn_continuations(&drawing, &expanded, &lowered.drawn)
    {
        if arguments.get("--failure").is_some() {
            if let Some(path) = arguments.get("--choices")
                && let Ok(text) = chosen(&inputs, &lowered.choices, &expanded, &name)
            {
                let _ = std::fs::write(Path::new(path), text.as_bytes());
            }
            drawn_for_the_record(&arguments, &inputs, &lowered.drawn);
        }
        return failed(&arguments, Stage::FINISH, Failure::Refused(words));
    }
    // Check authored `interface(...)` sites, landmarks, and `line_at` positions
    // against the finished cell before emitting outputs. If file serialization
    // (e.g., GDS writing) already failed before producing `--cells`, surface
    // that failure directly rather than reporting `--cells` as unavailable.
    if let Some(written) = checked.written.as_ref()
        && written.failure.is_some()
        && !written.files.iter().any(|(flag, _)| *flag == "--cells")
        && let Some(failure) = checked.written.take().and_then(|w| w.failure)
    {
        return failed(&arguments, Stage::FILES, failure);
    }
    let authored_interface: Option<physical_interface_rust_proto::ledare::PhysicalInterface> =
        if expanded.authored_interface.is_set()
            || arguments.get("--authored-interface-out").is_some()
            || arguments.get("--subcell-interface-out").is_some()
        {
            let outline = match finished_outline(checked.written.as_ref()) {
                Ok(outline) => outline,
                Err(words) => return failed(&arguments, Stage::FINISH, Failure::Unread(words)),
            };
            match draw_authored_interface::check_and_emit(
                &drawing,
                &inputs,
                &expanded,
                &lowered.drawn,
                outline,
            ) {
                Ok(Some(iface)) => Some(iface),
                Ok(None) => {
                    if arguments.get("--authored-interface-out").is_some() {
                        return failed(
                            &arguments,
                            Stage::FINISH,
                            Failure::Refused(
                                "checked_interface is enabled, but this layout does not declare \
                                 an explicit `interface(...)`"
                                    .to_string(),
                            ),
                        );
                    }
                    None
                }
                Err(words) => {
                    if arguments.get("--failure").is_some() {
                        if let Some(path) = arguments.get("--choices")
                            && let Ok(text) = chosen(&inputs, &lowered.choices, &expanded, &name)
                        {
                            let _ = std::fs::write(Path::new(path), text.as_bytes());
                        }
                        drawn_for_the_record(&arguments, &inputs, &lowered.drawn);
                    }
                    return failed(&arguments, Stage::FINISH, Failure::Refused(words));
                }
            }
        } else {
            None
        };
    let authored_interface_bytes: Option<Vec<u8>> =
        authored_interface.as_ref().map(Message::encode_to_vec);
    // For checked private subcells, bind authored private site keys onto the
    // subcell's `DrawingBindings` before writing `--drawing-bindings` so
    // parent flattening retains private authored site identities instead of
    // synthetic pin-order keys.
    if inputs.part.is_some()
        && let Some(iface) = authored_interface.as_ref()
        && let Some(written) = checked.written.as_mut()
    {
        let cells_bytes = written
            .files
            .iter()
            .find(|(flag, _)| *flag == "--cells")
            .map(|(_, bytes)| bytes.clone());
        if let Some(cells_bytes) = cells_bytes
            && let Ok(lib) = build_decode::decode::<cell_rust_proto::ledare::Library>(&cells_bytes)
            && let Ok(tree) = cell_tree::Tree::of(lib, cells_bytes)
            && let Some((_, db_bytes)) = written
                .files
                .iter_mut()
                .find(|(flag, _)| *flag == "--drawing-bindings")
            && let Ok(raw_db) = build_decode::decode::<
                physical_interface_rust_proto::ledare::DrawingBindings,
            >(db_bytes)
        {
            let bound =
                physical_interface::drawing_bindings::bind_authored_sites_to_drawing_bindings(
                    &raw_db, iface, &tree,
                );
            *db_bytes = bound.encode_to_vec();
        }
    }
    // The files, each where its flag names it, in turn, as `generate.write`
    // writes them, until one fails.
    if let Some(written) = checked.written {
        for (flag, bytes) in &written.files {
            if let Some(path) = arguments.get(flag) {
                let wrote = files_written(&arguments, Stage::FILES, path, bytes);
                if wrote != ExitCode::SUCCESS {
                    return wrote;
                }
            }
        }
        if let Some(failure) = written.failure {
            return failed(&arguments, Stage::FILES, failure);
        }
    }
    if let Some(path) = arguments.get("--authored-interface-out")
        && let Some(bytes) = authored_interface_bytes.as_deref()
    {
        let wrote = files_written(&arguments, Stage::FILES, path, bytes);
        if wrote != ExitCode::SUCCESS {
            return wrote;
        }
    }
    if let Some(path) = arguments.get("--subcell-interface-out") {
        let bytes = authored_interface_bytes.as_deref().unwrap_or(&[]);
        let wrote = files_written(&arguments, Stage::FILES, path, bytes);
        if wrote != ExitCode::SUCCESS {
            return wrote;
        }
    }
    // What its lowering chose, in the diagram's names (`_choices`), then,
    // of the block's own layout, what the lowering drew and the rows that it
    // drew on (`_lowering_snapshot`), which no subcell's drawing writes.
    if let Some(path) = arguments.get("--choices") {
        let text = match chosen(&inputs, &lowered.choices, &expanded, &name) {
            Ok(text) => text,
            Err(Unchosen::Unread(said)) => {
                eprintln!("{said}");
                return ExitCode::from(1);
            }
            // A place that the diagram's text doesn't decode to, the strict
            // decoding's UnicodeDecodeError, a ValueError of `_choices`,
            // refused after the step's banner; for a caller that asks for the
            // record, what the lowering drew written first, as `finish`'s
            // refusal writes it.
            Err(Unchosen::Undecoded(words)) => {
                if arguments.get("--failure").is_some() {
                    drawn_for_the_record(&arguments, &inputs, &lowered.drawn);
                }
                return failed(
                    &arguments,
                    Stage::CHOICES,
                    Refusal::raised_as("UnicodeDecodeError", words),
                );
            }
        };
        let wrote = files_written(&arguments, Stage::CHOICES, path, text.as_bytes());
        if wrote != ExitCode::SUCCESS {
            return wrote;
        }
    }
    if inputs.part.is_some() {
        return ExitCode::SUCCESS;
    }
    if let Some(path) = arguments.get("--drawn") {
        // Written again of its values, as `message_of` writes it, not as
        // the lowering wrote it.
        let wrote = files_written(
            &arguments,
            Stage::DRAWN,
            path,
            &lowered.drawn.encode_to_vec(),
        );
        if wrote != ExitCode::SUCCESS {
            return wrote;
        }
    }
    if let Some(path) = arguments.get("--lowered-rows")
        && let Some(native) = drawing.rows.native.as_ref()
    {
        let rows = match native.placed() {
            Some(Ok(placed)) => placed.rows.as_option().map(|rows| rows.encode_to_vec()),
            Some(Err(error)) => {
                eprintln!("draw: the rows placed: {error}");
                return ExitCode::from(1);
            }
            None => None,
        };
        if let Some(rows) = rows {
            return files_written(&arguments, Stage::DRAWN, path, &rows);
        }
    }
    ExitCode::SUCCESS
}

/// Exact outline bounding box of the finished cell library written to `--cells`,
/// computed via `cell_tree::Tree::read` and `cell_box::bbox` to match
/// `physical_interface_tool`'s outline calculation bit-for-bit.
fn finished_outline(written: Option<&draw_finishing::Written>) -> Result<geometry::Rect, String> {
    let bytes = written
        .and_then(|w| {
            w.files
                .iter()
                .find(|(flag, _)| *flag == "--cells")
                .map(|(_, bytes)| bytes.as_slice())
        })
        .ok_or_else(|| {
            "finished cell library (`--cells`) is unavailable for outline".to_string()
        })?;
    let tree = cell_tree::Tree::read(bytes.to_vec())
        .map_err(|e| format!("failed to build finished cell tree: {e:?}"))?;
    cell_box::bbox(&tree).map_err(|e| format!("failed to compute finished cell outline: {e:?}"))
}

/// `bytes` written to the file that the step's own flag names, `path`, as
/// given: where it can't be, the OSError of its class and words
/// (`draw_inputs::os_unread`), at `stage`, the step that writes it.
fn files_written(arguments: &Arguments, stage: Stage, path: &OsStr, bytes: &[u8]) -> ExitCode {
    match std::fs::write(Path::new(path), bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => failed(arguments, stage, draw_inputs::os_unread(path, path, &error)),
    }
}

/// What the lowering drew, `drawn`, written where `--drawn` names it, of the
/// block's own layout, as a drawing writes it, before a refusal of `finish`
/// or of the choices, for a caller that asks for the failure's record: a
/// failure to write it leaves the refusal the step's own.
fn drawn_for_the_record(
    arguments: &Arguments,
    inputs: &Inputs,
    drawn: &lowering_rust_proto::ledare::lowering::Drawn,
) {
    if let Some(path) = arguments.get("--drawn")
        && inputs.part.is_none()
    {
        let _ = std::fs::write(Path::new(path), drawn.encode_to_vec());
    }
}

/// Why what the lowering chose can't be said in the diagram's names: the
/// diagram's text, which can't be read again, said as the program says it;
/// or a place that its text doesn't decode to, `_choices`' ValueError's
/// words.
enum Unchosen {
    Unread(String),
    Undecoded(String),
}

/// What the lowering chose, `choices`, in the diagram's names, as
/// `_choices` writes them (`draw_choices`), of the diagram's or script's
/// text read again, named `name`.
fn chosen(
    inputs: &Inputs,
    choices: &lowering_rust_proto::ledare::lowering::Choices,
    expanded: &Expanded,
    name: &str,
) -> Result<String, Unchosen> {
    let text = std::fs::read(inputs.source.path()).map_err(|error| {
        Unchosen::Unread(format!(
            "draw: {}: {error}",
            inputs.source.path().as_os_str().to_string_lossy()
        ))
    })?;
    let subcell = inputs.part.as_ref().map_or("", |part| part.name.as_str());
    let found = draw_choices::reported(choices, expanded, name, &text, subcell)
        .map_err(|draw_choices::Undecoded(words)| Unchosen::Undecoded(words))?;
    Ok(draw_choices::text_of(&found))
}

/// `bytes` written to the file `path`, which the program's own flag names.
fn written(path: &OsStr, bytes: &[u8]) -> ExitCode {
    match std::fs::write(path, bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("draw: {}: {error}", path.to_string_lossy());
            ExitCode::from(1)
        }
    }
}

/// The flags of the lowering's limits that the program was given
/// (`draw_arguments::LIMITS`), each as `--name=value`, in their order, which
/// each request's run passes on: none of a build's.
fn limit_flags(arguments: &Arguments) -> Vec<OsString> {
    draw_arguments::LIMITS
        .iter()
        .filter_map(|flag| {
            let value = arguments.get(flag)?;
            let mut word = OsString::from(format!("{flag}="));
            word.push(value);
            Some(word)
        })
        .collect()
}

/// `failure`, at `stage`, the step that failed, printed as the Python's
/// step printed it, and its status; its record, where a caller asks for
/// it, with the stage, what the words of the lowering's own refusal were
/// made from, where it is one, and the class that the Python's step raised
/// a refusal as, where it isn't LayoutError.
fn failed(arguments: &Arguments, stage: Stage, failure: impl Into<Refusal>) -> ExitCode {
    let refusal = failure.into();
    // Each part of it apart, for a caller in a tool's process, which names
    // the file (`--failure`, draw_failure.proto): a failure to write it said,
    // and the failure's own words printed all the same.
    if let Some(path) = arguments.get("--failure")
        && let Err(error) = std::fs::write(path, failure_record(&refusal, stage).encode_to_vec())
    {
        eprintln!("draw: {}: {error}", path.to_string_lossy());
    }
    match refusal.failure {
        Failure::Exit(words) => {
            eprintln!("{words}");
            ExitCode::from(1)
        }
        Failure::Refused(words) => {
            eprintln!("{}", stick_failures::banner(arguments, &words));
            ExitCode::from(1)
        }
        Failure::Unread(words) => {
            eprintln!("draw: {words}");
            ExitCode::from(1)
        }
        Failure::Raised(raised) => {
            eprintln!("draw: {}", raised.said());
            ExitCode::from(1)
        }
    }
}

/// `refusal`'s record, each part apart (draw_failure.proto): a refusal's
/// and a SystemExit's words, and a raised error's class, what it failed
/// of, its words and an OSError's errno, strerror and filename; of an error
/// that no part names, its words whole, of no class; the step that failed,
/// `stage`; of the lowering's own refusal, what its words were made from;
/// and of a refusal that the Python raised as another class than
/// LayoutError, that class.
fn failure_record(refusal: &Refusal, stage: Stage) -> DrawFailure {
    use buffa::EnumValue;
    let mut record = failure_parts(&refusal.failure);
    record.stage = EnumValue::from(stage);
    record.refusal_class = refusal.class.to_string();
    if let Some(lowering) = refusal.lowering.as_deref() {
        use draw_failure_rust_proto::ledare::__buffa::oneof::draw_failure::RoomFound;
        record.lowering = lowering
            .failure
            .clone()
            .map_or_else(MessageField::none, MessageField::some);
        record.limits = lowering
            .limits
            .clone()
            .map_or_else(MessageField::none, MessageField::some);
        record.room_found = lowering.room.clone().map(|room| match room {
            draw_lowering::RoomRecord::Found(room) => RoomFound::Room(room),
            draw_lowering::RoomRecord::None => RoomFound::NoRoom(true),
            draw_lowering::RoomRecord::Unfound(why) => RoomFound::RoomUnfound(why),
            draw_lowering::RoomRecord::Limit(limit) => RoomFound::RoomLimit(limit),
        });
    }
    record
}

/// `failure`'s own parts (`failure_record`).
fn failure_parts(failure: &Failure) -> DrawFailure {
    use buffa::EnumValue;
    let (kind, words) = match failure {
        Failure::Exit(words) => (Kind::EXIT, words.clone()),
        Failure::Refused(words) => (Kind::REFUSED, words.clone()),
        Failure::Unread(words) => (Kind::RAISED, words.clone()),
        Failure::Raised(raised) => {
            return DrawFailure {
                kind: EnumValue::from(Kind::RAISED),
                error_class: raised.class.clone(),
                words: raised.words.clone(),
                at: raised.at.clone(),
                errno: raised.errno,
                strerror: raised.strerror.clone(),
                filename: raised.filename.clone(),
                ..Default::default()
            };
        }
    };
    DrawFailure {
        kind: EnumValue::from(kind),
        words,
        ..Default::default()
    }
}

/// What the step read, as read.proto holds it.
///
/// `Read.source` is serialized data, so a non-UTF-8 source basename is refused
/// instead of silently mapped to lossy U+FFFD, while non-`--read` paths keep
/// raw `OsStr` file I/O.
fn read_of(arguments: &Arguments, inputs: &Inputs) -> Result<Read, Failure> {
    let source = inputs
        .source
        .raw_name()
        .to_str()
        .ok_or_else(|| Failure::Unread("source name is not UTF-8".to_string()))?
        .to_string();
    Ok(Read {
        block: arguments.utf8("--block").unwrap_or_default().to_string(),
        pdk: arguments.utf8("--pdk").unwrap_or_default().to_string(),
        variant: arguments.utf8("--variant").unwrap_or_default().to_string(),
        script: matches!(inputs.source, Source::Script(_)),
        source,
        part: inputs
            .part
            .as_ref()
            .map(|part| part.name.clone())
            .unwrap_or_default(),
        parameters: inputs.message.clone(),
        top: inputs.package.top.clone(),
        children: inputs
            .children
            .iter()
            .map(|child| read::Child {
                source: child.source().to_string(),
                top: child.top().to_string(),
                pdk: child.pdk().to_string(),
                ..Default::default()
            })
            .collect(),
        subcells: inputs
            .subcells
            .iter()
            .map(|subcell| read::Subcell {
                part: subcell
                    .part
                    .as_option()
                    .map(|part| part.name.clone())
                    .unwrap_or_default(),
                top: subcell
                    .cells
                    .as_option()
                    .map(|cells| cells.top.clone())
                    .unwrap_or_default(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    })
}

/// Each message of `held`, decoded.
fn decoded<M: Message>(held: &[Held<Object, M>]) -> Result<Vec<M>, buffa::DecodeError> {
    held.iter().map(Held::decoded).collect()
}

/// The drawing's state once its rows are placed, as placed.proto holds it:
/// each message that the state holds as its bytes decoded, and the cell
/// moved into it.
fn placed_of(drawing: Drawing) -> Result<Placed, buffa::DecodeError> {
    let Drawing {
        statements,
        orders,
        own,
        rows,
        cell,
        choices,
        fill_exclusions,
        // The state holds no request: `--placed-again` writes the last.
        again: _,
        unrouted: _,
        provenance: _,
    } = drawing;
    fn lowered(objects: &[Object]) -> Vec<&[u8]> {
        objects
            .iter()
            .filter_map(|o| match o {
                Object::Lowered(bytes) => Some(bytes.as_slice()),
                _ => None,
            })
            .collect()
    }
    fn decode<M: Message + Default>(bytes: &[u8]) -> Result<M, buffa::DecodeError> {
        build_decode::decode(bytes)
    }
    let mut orders_found: Vec<statements_rust_proto::ledare::Statement> = orders
        .records()
        .iter()
        .filter_map(|record| match &record.object {
            Object::Stated(stated) => Some(statements::to_message(stated)),
            _ => None,
        })
        .collect();
    // As a set holds them, in no order of its own: by their bytes.
    orders_found.sort_by_key(Message::encode_to_vec);
    let mut abutting: Vec<String> = own.abutting.iter().map(|e| e.name().to_string()).collect();
    abutting.sort();
    let mut vias_found: Vec<String> = own.vias_found.iter().cloned().collect();
    vias_found.sort();
    let count = |n: usize| n as i64;
    let (frames, between) = &rows.gap_sources;
    Ok(Placed {
        stated: statements
            .records()
            .iter()
            .filter_map(|record| match &record.object {
                Object::Stated(stated) => Some(statements::to_message(stated)),
                _ => None,
            })
            .collect(),
        drawn: own
            .drawn
            .entries()
            .iter()
            .map(|(name, count)| Count {
                name: name.clone(),
                count: *count,
                ..Default::default()
            })
            .collect(),
        rows: match rows.native.as_ref().and_then(|native| native.placed()) {
            Some(placed) => MessageField::some(placed?),
            None => MessageField::none(),
        },
        native_at: rows.native_at.iter().copied().map(count).collect(),
        before_rows: rows.before_rows.iter().copied().map(count).collect(),
        after_rows: rows.after_rows.iter().copied().map(count).collect(),
        descriptions: rows.descriptions.clone(),
        dummies: decoded(&rows.dummies)?,
        libraries: decoded(&rows.libraries)?,
        modules: decoded(&rows.modules)?,
        subcells: decoded(&rows.subcells)?,
        meets: decoded(&rows.meets)?,
        fill_groups: decoded(&rows.fill_groups)?,
        frame_gap_sources: frames
            .iter()
            .map(|sources| Sources {
                sources: sources.clone(),
                ..Default::default()
            })
            .collect(),
        gap_sources: between.clone(),
        instances: rows
            .instances
            .entries()
            .iter()
            .filter_map(|(_, object)| match object {
                Object::Instance(at) => cell.placements.get(*at).cloned(),
                Object::Flattened(placement) => Some((**placement).clone()),
                _ => None,
            })
            .collect(),
        row_cells: rows
            .row_cells
            .into_iter()
            .filter_map(|object| match object {
                Object::RowCell(placed) => {
                    // Its own axis is the strips' alone, which this
                    // drawing has written already.
                    let RowCell_ {
                        name,
                        row,
                        shapes,
                        bbox,
                        own_axis: _,
                    } = *placed;
                    Some(RowCell {
                        name,
                        row,
                        shapes,
                        bbox: MessageField::some(cell_rust_proto::ledare::Rect {
                            x0: bbox.x0,
                            y0: bbox.y0,
                            x1: bbox.x1,
                            y1: bbox.y1,
                            ..Default::default()
                        }),
                        ..Default::default()
                    })
                }
                _ => None,
            })
            .collect(),
        cell: MessageField::some(cell),
        abutting,
        positions: own
            .positions
            .entries()
            .iter()
            .map(|(name, count)| Count {
                name: name.clone(),
                count: *count,
                ..Default::default()
            })
            .collect(),
        lowerings: own.lowerings as i64,
        cuts_kept: own
            .cuts_kept
            .entries()
            .iter()
            .map(
                |(choice, why)| lowering_rust_proto::ledare::lowering::CutKept {
                    choice: choice.clone(),
                    why: why.clone(),
                    ..Default::default()
                },
            )
            .collect(),
        vias_found,
        named_cuts: lowered(&own.named_cuts)
            .into_iter()
            .map(decode)
            .collect::<Result<_, _>>()?,
        single_vias: lowered(&own.single_vias)
            .into_iter()
            .map(decode)
            .collect::<Result<_, _>>()?,
        to_edges: lowered(&own.to_edges)
            .into_iter()
            .map(decode)
            .collect::<Result<_, _>>()?,
        meeting: lowered(&own.meeting)
            .into_iter()
            .map(decode)
            .collect::<Result<_, _>>()?,
        reserved_pads: own
            .reserved_pads
            .iter()
            .map(|r| cell_rust_proto::ledare::Rect {
                x0: r.x0,
                y0: r.y0,
                x1: r.x1,
                y1: r.y1,
                ..Default::default()
            })
            .collect(),
        orders_found,
        choices: choices
            .iter()
            .map(|bytes| decode(bytes))
            .collect::<Result<_, _>>()?,
        fill_exclusions: fill_exclusions
            .into_iter()
            .map(|f| FillExclusion {
                members: f.members,
                rows: f.rows,
                why: f.why,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    })
}
