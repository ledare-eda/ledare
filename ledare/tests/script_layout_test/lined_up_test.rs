// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `lined_up`, //ledare/tests/stick_block_test's stick diagram and this
//! package's script of the same schematic and child, as their layout
//! actions drew them on both PDKs (proposals/done/line_up.md, step 2):
//!
//! - the two draw the same cell: one name, its placements, shapes and pins
//!   the same, but for the order in which the lowering wrote the shapes, as
//!   a script's graph holds a cell's pin where the first thing that meets it
//!   is written, and the names of their vias' cuts, each format's names;
//! - in each drawn cell X3's pin of mid stands with its middle within a
//!   grid step of X2's, which `line_up` stands it under, at the right end
//!   of the upper row, X1 and X2, whose middle is the axis;
//! - each cell moved with its row and none across, the rows as placed
//!   before the lowering, each pin as placed moved up by its row's move, the
//!   gap between the rows wider on gf180mcuD, where the track of s on m2
//!   between them needs room that the rules' stacking doesn't leave, so
//!   that the drawing placed the rows again, lined up, and on sky130A as
//!   placed.
//!
//! Each PDK's files are an environment variable's, `<diagram cells>|<script
//! cells>|<diagram rows>|<script rows>`, the rows as `place_rows` placed
//! them before the lowering.

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, Library, cell};
use geometry::{Rect, Transform};
use placed_rust_proto::ledare::rows::Rows;

/// Each PDK and the variable that names its files.
const PDKS: [(&str, &str); 2] = [("gf180mcuD", "GF180MCUD"), ("sky130A", "SKY130A")];

/// The manufacturing grid of both PDKs, to which a line-up rounds its move.
const GRID: i64 = 5;

/// The rows of cells and their instances, from the top down.
const ROWS: [(&str, &[&str]); 2] = [("upper", &["X1", "X2"]), ("lower", &["X3"])];

fn bytes(path: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let file = runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(&file).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// A cell as a format drew it, and its rows as placed before the lowering.
struct Drawn {
    format: &'static str,
    library: Library,
    rows: Rows,
}

/// Each PDK's diagram and script, as drawn.
fn drawn() -> Vec<(&'static str, [Drawn; 2])> {
    PDKS.iter()
        .map(|&(pdk, variable)| {
            let files = std::env::var(variable).unwrap_or_else(|_| panic!("{variable}"));
            let [diagram_cells, script_cells, diagram_rows, script_rows] =
                <[&str; 4]>::try_from(files.split('|').collect::<Vec<_>>())
                    .unwrap_or_else(|_| panic!("{variable}: four files"));
            let read = |format, cells: &str, rows: &str| Drawn {
                format,
                library: Library::decode_from_slice(&bytes(cells)).expect("the cells"),
                rows: Rows::decode_from_slice(&bytes(rows)).expect("the rows"),
            };
            (
                pdk,
                [
                    read("diagram", diagram_cells, diagram_rows),
                    read("script", script_cells, script_rows),
                ],
            )
        })
        .collect()
}

fn rect(r: Option<&cell_rust_proto::ledare::Rect>) -> Rect {
    let r = r.cloned().unwrap_or_default();
    Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
    }
}

/// The geometry of the cell of `library` named `name`.
fn geometry_of<'a>(library: &'a Library, name: &str) -> &'a Geometry {
    let found = (library.cells.iter())
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no cell {name}"));
    match &found.body {
        Some(cell::Body::Geometry(geometry)) => geometry,
        other => panic!("{name}: {other:?}"),
    }
}

/// The pins of `port` of the cell that the top places as `instance`, where
/// the placement stands them.
fn pins(library: &Library, instance: &str, port: &str) -> Vec<Rect> {
    let top = geometry_of(library, &library.top);
    let placement = (top.placements.iter())
        .find(|p| p.name == instance)
        .unwrap_or_else(|| panic!("no instance {instance}"));
    let placed = Transform {
        x: placement.x,
        y: placement.y,
        rotation: placement.rotation,
        mirror: placement.mirror,
    };
    let found: Vec<Rect> = (geometry_of(library, &placement.cell).pins.iter())
        .filter(|p| p.net == port)
        .map(|p| {
            placed
                .checked_rect(&rect(p.rect.as_option()))
                .expect("within 64 bits")
        })
        .collect();
    assert!(!found.is_empty(), "{instance} has no pin of {port}");
    found
}

/// Four times the middle across of a set of pins: twice its leftmost pin's
/// middle and twice its rightmost's, as a line-up reads a set.
fn four_middle(pins: &[Rect]) -> i64 {
    let twice: Vec<i64> = pins.iter().map(|r| r.x0 + r.x1).collect();
    twice.iter().min().expect("a pin") + twice.iter().max().expect("a pin")
}

/// Each message's bytes, sorted: a list compared whatever its order.
fn sorted<M: Message>(messages: &[M]) -> Vec<Vec<u8>> {
    let mut found: Vec<Vec<u8>> = messages.iter().map(Message::encode_to_vec).collect();
    found.sort();
    found
}

#[test]
fn the_diagram_and_the_script_draw_the_same_cell() {
    for (pdk, [diagram, script]) in drawn() {
        assert_eq!(diagram.library.top, script.library.top, "{pdk}");
        let names = |library: &Library| -> Vec<String> {
            let mut found: Vec<String> = library.cells.iter().map(|c| c.name.clone()).collect();
            found.sort();
            found
        };
        assert_eq!(names(&diagram.library), names(&script.library), "{pdk}");
        for cell in &diagram.library.cells {
            let (ours, theirs) = (
                geometry_of(&diagram.library, &cell.name),
                geometry_of(&script.library, &cell.name),
            );
            assert_eq!(
                sorted(&ours.placements),
                sorted(&theirs.placements),
                "{pdk}: {}'s placements",
                cell.name
            );
            assert_eq!(
                sorted(&ours.shapes),
                sorted(&theirs.shapes),
                "{pdk}: {}'s shapes",
                cell.name
            );
            assert_eq!(
                sorted(&ours.pins),
                sorted(&theirs.pins),
                "{pdk}: {}'s pins",
                cell.name
            );
        }
    }
}

#[test]
fn the_narrow_row_stands_lined_up_under_the_wide_rows_right_end() {
    for (pdk, formats) in drawn() {
        for d in &formats {
            let label = format!("{} on {pdk}", d.format);
            let stands = four_middle(&pins(&d.library, "X2", "d"));
            let moved = four_middle(&pins(&d.library, "X3", "d"));
            assert!(
                (moved - stands).abs() < 4 * GRID,
                "{label}: X3's pin of mid stands {} nm from X2's",
                f64::from(i32::try_from(moved - stands).expect("near")) / 4.0
            );
            // The upper row's middle is the axis, so its right cell's pin
            // stands right of it, and X3, alone in its row, off it.
            assert!(stands > 0, "{label}: X2's pin of mid at {}", stands / 4);
            assert!(
                four_middle(&pins(&d.library, "X1", "d")) < 0,
                "{label}: X1 right of the axis"
            );
        }
    }
}

#[test]
fn the_lowering_placed_the_rows_again_lined_up() {
    for (pdk, formats) in drawn() {
        for d in &formats {
            let label = format!("{} on {pdk}", d.format);
            let mut moved = Vec::new();
            for (row, instances) in ROWS {
                let placed = (d.rows.rows.iter())
                    .find(|r| r.name == row)
                    .unwrap_or_else(|| panic!("{label}: no row {row}"));
                // How far up the drawing moved the row: of its first cell's
                // first pin, which every other pin of the row is held to.
                let mut by: Option<i64> = None;
                for contact in &placed.contacts {
                    // `<row>.<instance>.<port>`.
                    let mut parts = contact.name.split('.');
                    let (_, instance, port) = (
                        parts.next(),
                        parts.next().expect("an instance"),
                        parts.next().expect("a port"),
                    );
                    assert!(instances.contains(&instance), "{label}: {}", contact.name);
                    let was = rect(contact.shape.as_option().and_then(|s| s.rect.as_option()));
                    let drawn = pins(&d.library, instance, port);
                    let dy = *by.get_or_insert(drawn[0].y0 - was.y0);
                    assert!(
                        drawn.contains(&Rect {
                            x0: was.x0,
                            y0: was.y0 + dy,
                            x1: was.x1,
                            y1: was.y1 + dy,
                        }),
                        "{label}: {} as placed, {was:?}, moved up {dy} nm, isn't among the drawn \
                         pins {drawn:?}",
                        contact.name
                    );
                }
                moved.push(by.unwrap_or_else(|| panic!("{label}: {row} has no pins")));
            }
            let (upper, lower) = (moved[0], moved[1]);
            if pdk == "gf180mcuD" {
                assert!(
                    upper > lower,
                    "{label}: the gap between the rows is no wider than placed, the upper row \
                     moved {upper} nm and the lower {lower} nm"
                );
            } else {
                assert_eq!((upper, lower), (0, 0), "{label}: the rows stand as placed");
            }
        }
    }
}
