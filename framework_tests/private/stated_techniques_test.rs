// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The blocks' stated techniques held by the drawing program's `finish`
//! (proposals/done/layout_in_rust.md, "The tests of the Python drawing's own
//! state"): each of six blocks drawn by the program's own steps, in this
//! process, on the command line that its layout action ran (its drawing
//! lines' manifest, `<block>_<pdk>_drawing_lines`), as the program's `main`
//! runs them: its inputs read (`draw_inputs::read`), its rows placed
//! (`draw_rows::placed`), its graph lowered and applied and the expansion's
//! sayings done (`draw_lowering`), then `finish` (`draw_finishing::checked`).
//! Between the last two, as no input of the program carries it, metal of
//! another net is drawn over a row that the diagram keeps clear (`keep_clear`),
//! or between a column and its shield (`shield`): the one thing that the
//! test sets by hand, placed from the drawing's own state as each block's
//! Python case placed it. `finish` refuses the block in the check's words,
//! so that the glue that gathers the statements and the shapes for the
//! checks (draw/finishing_techniques.rs, `stated_techniques`) is held end
//! to end on the blocks that state them, and a block that stopped stating
//! its check fails for want of the refusal.
//!
//!     stated_techniques_test --<case>=<manifest's rlocation> ...

use buffa::MessageField;
use cell_rust_proto::ledare::{Rect, Shape};
use draw_inputs::{Failure, Inputs, Source};
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use std::ffi::OsString;
use std::path::PathBuf;

/// The flags whose values hold two words, `<a>|<b>`, each of which may be
/// a file, as drawing_lines.py's `_BARRED`: a callee's at its first `|`,
/// a child's at its last.
const BARRED: [&str; 2] = ["--callee", "--child-cells"];

fn runfiles() -> runfiles::Runfiles {
    runfiles::Runfiles::create().expect("the test's runfiles")
}

/// The file of the runfiles at `place`, which must be there.
fn place(files: &runfiles::Runfiles, place: &str) -> PathBuf {
    runfiles::rlocation!(files, place)
        .filter(|path| path.exists())
        .unwrap_or_else(|| panic!("{place}: the runfiles don't hold it"))
}

/// `word`, a file of the execution root that the runfiles hold, as their
/// path to it, else `word` itself, as drawing_lines.py's `located`.
fn located(word: &str, files: &runfiles::Runfiles) -> String {
    if word.is_empty() || word.starts_with('/') {
        return word.to_string();
    }
    let within = if word.starts_with("bazel-out/") && word.matches('/').count() >= 3 {
        word.splitn(4, '/').nth(3).unwrap_or(word)
    } else {
        word
    };
    let place = match within.strip_prefix("external/") {
        Some(external) => external.to_string(),
        None => format!("_main/{within}"),
    };
    if place
        .split('/')
        .any(|part| part == ".." || part == "." || part.is_empty())
    {
        return word.to_string();
    }
    match runfiles::rlocation!(files, &place) {
        Some(path) if path.exists() => path.to_string_lossy().into_owned(),
        _ => word.to_string(),
    }
}

/// The block's own drawing's command line that the manifest at the
/// rlocation `manifest` names (its `line` entry, a word a line), each word
/// that is a file where the runfiles hold it, as drawing_lines.py's
/// `mapped`.
fn line(manifest: &str) -> Vec<OsString> {
    let files = runfiles();
    let text = std::fs::read_to_string(place(&files, manifest)).expect("the manifest");
    let entry = text
        .lines()
        .find_map(|entry| entry.strip_prefix("line "))
        .unwrap_or_else(|| panic!("{manifest}: names no drawing's line"));
    let words = std::fs::read_to_string(place(&files, entry)).expect("the drawing's line");
    words
        .lines()
        .map(|word| {
            let Some((flag, value)) = word.split_once('=') else {
                return located(word, &files);
            };
            if BARRED.contains(&flag) && value.contains('|') {
                let (first, second) = if flag == "--child-cells" {
                    value.rsplit_once('|').expect("it holds a `|`")
                } else {
                    value.split_once('|').expect("it holds a `|`")
                };
                format!(
                    "{flag}={}|{}",
                    located(first, &files),
                    located(second, &files)
                )
            } else {
                format!("{flag}={}", located(value, &files))
            }
        })
        .map(OsString::from)
        .collect()
}

/// What a step failed of, for the test's message.
fn said(failure: &Failure) -> String {
    format!("{failure:?}")
}

/// The block drawn on `argv`, its drawing's command line, by the program's
/// steps up to `finish`, as its `main` runs them, `edit` given the
/// expansion that the lowering reads, as it is read: the drawing and its
/// inputs, ready for `finish`.
fn lowered(argv: &[OsString], edit: impl FnOnce(&mut Expanded)) -> (Drawing, Inputs) {
    let arguments = draw_arguments::parse(argv).expect("the build's command line");
    let mut inputs = draw_inputs::read(&arguments).unwrap_or_else(|f| panic!("{}", said(&f)));
    let block = arguments.printed("--block");
    let rows = arguments.get("--rows").unwrap_or_default();
    let mut drawing =
        draw_rows::placed(&block, rows, &mut inputs).unwrap_or_else(|f| panic!("{}", said(&f)));
    let mut expanded: Expanded =
        draw_inputs::decoded(arguments.get("--expanded").unwrap_or_default())
            .unwrap_or_else(|f| panic!("{}", said(&f)));
    edit(&mut expanded);
    let name = inputs
        .part
        .as_ref()
        .map_or_else(|| inputs.source.name(), |part| part.name.clone());
    let path = inputs.source.path().as_os_str().to_os_string();
    let script = matches!(inputs.source, Source::Script(_));
    let said_of = draw_lowering::Said {
        block: &block,
        name: &name,
        path: &path,
        script,
    };
    // At a build's limits, as the block's layout action lowers it.
    let lowering = draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said_of, &[])
        .unwrap_or_else(|refusal| panic!("{}", said(&refusal.failure)));
    draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowering.result,
        lowering.moved,
        &lowering.choices,
    )
    .unwrap_or_else(|refusal| panic!("{}", said(&refusal.failure)));
    draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said_of)
        .unwrap_or_else(|refusal| panic!("{}", said(&refusal.failure)));
    (drawing, inputs)
}

/// `finish`'s refusal of the drawing, None where it finished it: a check
/// that fails at once (`Failure`) is the test's failure.
fn refusal(drawing: &mut Drawing, inputs: &mut Inputs) -> Option<String> {
    let (checked, failure) = draw_finishing::checked(drawing, inputs);
    if let Some(failure) = failure {
        panic!("finish failed: {}", said(&failure));
    }
    checked.refusal
}

/// The active area of the row `name` as the drawing's rows stand once
/// lowered, placed again where the lowering widened them: a transistor
/// row's diffusion, as the Python's `NativeRow.active` held it.
fn active(drawing: &Drawing, name: &str) -> Rect {
    let placed = drawing
        .rows
        .native
        .as_ref()
        .and_then(|native| native.placed())
        .expect("the drawing's rows are placed")
        .expect("their placement decodes");
    let rows = placed
        .rows
        .as_option()
        .expect("the placement holds its rows");
    let (_, extra) = rows
        .rows
        .iter()
        .zip(&placed.placed_rows)
        .find(|(row, _)| row.name == name)
        .unwrap_or_else(|| panic!("no row `{name}` among the drawing's rows"));
    extra
        .active
        .as_option()
        .cloned()
        .expect("the row has an active area")
}

/// A shape of `net` on `layer` at `rect`, drawn as the routing draws one.
fn shape(layer: &str, rect: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: MessageField::some(rect),
        ..Default::default()
    }
}

/// The argument `--<case>=<rlocation>` of the test's command line.
fn manifest(case: &str) -> String {
    let flag = format!("--{case}=");
    std::env::args()
        .find_map(|a| a.strip_prefix(&flag).map(str::to_string))
        .unwrap_or_else(|| panic!("no {flag} among the test's arguments"))
}

/// A block's row `row` kept clear, drawn over by metal of `net` on m3,
/// `wide` nm wide from 1000 nm right of the left end of the row's active
/// area, its whole height, as the block's Python case drew it: the refusal
/// that `finish` gives, None where it finishes the block. A row that the
/// drawing no longer has fails the case, rather than its metal standing
/// elsewhere.
fn crossed(case: &str, row: &str, net: &str, wide: i64) -> Option<String> {
    let argv = line(&manifest(case));
    let (mut drawing, mut inputs) = lowered(&argv, |_| {});
    let area = active(&drawing, row);
    let x0 = area.x0 + 1000;
    assert!(
        x0 + wide <= area.x1,
        "{case}: {row}'s active area is too narrow to stand over"
    );
    drawing.cell.shapes.push(shape(
        "m3",
        Rect {
            x0,
            y0: area.y0,
            x1: x0 + wide,
            y1: area.y1,
            ..Default::default()
        },
        net,
    ));
    refusal(&mut drawing, &mut inputs)
}

fn assert_refused(refused: Option<String>, words: &str) {
    let refused = refused.unwrap_or_else(|| panic!("finish drew the block, refusing nothing"));
    assert!(
        refused.contains(words),
        "{words:?} not in the refusal:\n{refused}"
    );
}

/// Metal of `a` drawn over the current DAC's source row r3, which its
/// diagram keeps clear of other nets.
fn current_dac() {
    assert_refused(crossed("current_dac", "r3", "a", 280), "keep_clear(");
}

/// Metal of ibias drawn over the OTA's input pair.
fn ota() {
    assert_refused(crossed("ota", "pair", "ibias", 280), "keep_clear(\"pair\")");
}

/// Metal of ibias drawn over the low-offset OTA's upper pair row.
fn ota_low_offset() {
    assert_refused(
        crossed("ota_low_offset", "pair1", "ibias", 280),
        "keep_clear(\"pair1\"",
    );
}

/// Metal of ibias drawn over the Miller OTA's mirror's upper row.
fn miller_ota() {
    assert_refused(crossed("miller_ota", "load1", "ibias", 280), "keep_clear(");
}

/// Metal of ibias drawn over the resistor-load preamplifier's quad's upper
/// row.
fn resistor_preamp() {
    assert_refused(
        crossed("resistor_preamp", "quad1", "ibias", 300),
        "keep_clear(\"quad1\"",
    );
}

/// The mirror bank's ibias column, the first of its tallest on m3, and
/// the shield of vss nearest on its right: metal of outc drawn between
/// them, a grid in from each, its column's whole height, as the block's
/// Python case drew it. The refusal, None where `finish` finishes it, and
/// the column's centre.
fn shielded() -> (Option<String>, i64) {
    let argv = line(&manifest("mirror_bank"));
    let (mut drawing, mut inputs) = lowered(&argv, |_| {});
    let rect = |s: &Shape| s.rect.as_option().cloned().unwrap_or_default();
    let column = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m3" && s.net == "ibias")
        .map(rect)
        // The first of the tallest, as the Python case's `max` took it,
        // where `max_by_key` takes the last.
        .reduce(|tallest, r| {
            if r.y1 - r.y0 > tallest.y1 - tallest.y0 {
                r
            } else {
                tallest
            }
        })
        .expect("ibias has a column on m3");
    let right = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m3" && s.net == "vss")
        .map(rect)
        .filter(|r| r.x0 >= column.x1)
        .min_by_key(|r| r.x0)
        .expect("vss shields ibias's column on its right");
    let grid = inputs.tech.grid();
    let (x0, x1) = (column.x1 + grid, right.x0 - grid);
    assert!(x0 < x1, "the shield stands within a grid of ibias's column");
    drawing.cell.shapes.push(shape(
        "m3",
        Rect {
            x0,
            y0: column.y0,
            x1,
            y1: column.y1,
            ..Default::default()
        },
        "outc",
    ));
    let centre = (column.x0 + column.x1) / 2;
    (refusal(&mut drawing, &mut inputs), centre)
}

/// `nm` in um as Python's `{:g}` writes it, for the shield's words.
fn um(nm: i64) -> String {
    let value = nm as f64 / 1000.0;
    let text = format!("{value}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_string)
}

fn mirror_bank() {
    let (refused, centre) = shielded();
    assert_refused(
        refused,
        &format!(
            "shield(\"ibias\", by=\"vss\"): ibias's m3 column at x = {} um has outc's m3 \
             nearest on its right",
            um(centre)
        ),
    );
}

fn main() {
    let cases: [(&str, fn()); 6] = [
        ("current_dac", current_dac),
        ("ota", ota),
        ("ota_low_offset", ota_low_offset),
        ("miller_ota", miller_ota),
        ("resistor_preamp", resistor_preamp),
        ("mirror_bank", mirror_bank),
    ];
    // A shard's cases, where the test is sharded (TEST_TOTAL_SHARDS), a case
    // a shard in turn.
    let total: usize = std::env::var("TEST_TOTAL_SHARDS")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(1);
    let index: usize = std::env::var("TEST_SHARD_INDEX")
        .ok()
        .and_then(|i| i.parse().ok())
        .unwrap_or(0);
    if let Ok(status) = std::env::var("TEST_SHARD_STATUS_FILE") {
        let _ = std::fs::write(status, b"");
    }
    for (k, (name, case)) in cases.iter().enumerate() {
        if k % total == index {
            let start = std::time::Instant::now();
            case();
            eprintln!("case {name}: {:.1} s", start.elapsed().as_secs_f64());
        }
    }
}
