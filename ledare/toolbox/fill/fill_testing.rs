// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the fill's tests on the PDKs' own generators share
//! (fill_generators_test.rs, fill_pattern_test.rs): a block's plan as the
//! fill reads it (`Plan`), and a drawn library filled by the fill's program,
//! run as a process as the layout's fill action runs it, of cells and a
//! circuit that state each block's plan (`filled`), read back by the crate
//! `gds`, which the fill reads its generators' output with too: the tests
//! judge the file that the program wrote with their own code, not the
//! program's.
//!
//! The program, the PDK's generators, its fill tool configuration and its
//! descriptor are runfiles that the test's environment names: `FILL_PROGRAM`,
//! `FILL_CONFIG`, `KLAYOUT`, `MAGIC` and `DESCRIPTOR`, and `PDK` the PDK's
//! name.
//!
//! Each placement of a drawn cell names its instance `X<k>`, `k` its index
//! among its placer's placements, as Ledare's GDS writer names an instance
//! (property 61), so that what the fill removed names each placement by its
//! path (`filled_with`).
//!
//! A block of a layout of several frames lists its strips (`Strips`,
//! `Geometry.strips`), which the `_with_strips` forms state beside each
//! block's plan.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::Message;
use cell_rust_proto::ledare::{FillStrip, Geometry, Library as Cells, Placement, cell};
use circuit_rust_proto::ledare::{Intent, Module, Netlist, Package, SymmetryPair, intent, module};
use config_rust_proto::ledare::toolbox::fill::FillConfig;
use fill_mirrored_rust_proto::ledare::fill::FillMirrored;
use fill_removed_rust_proto::ledare::fill::FillRemoved;
use gds::{Boundary, Element, ElementKind, Library, Point, Property, Reference, Structure};
use pdk_rust_proto::ledare::Pdk;

/// A rectangle, x0, y0, x1, y1, in nm.
pub type Box4 = (i64, i64, i64, i64);

/// A rectangle drawn on a GDS layer and datatype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rect {
    pub layer: u16,
    pub datatype: u16,
    pub corners: Box4,
}

/// A polygon drawn on a GDS layer and datatype: its points in nm.
pub type Drawing = ((u16, u16), Vec<(i64, i64)>);

/// A drawn cell: its rectangles, its polygons, and the cells that it
/// places, each at its origin in nm, unturned.
#[derive(Debug, Clone, Default)]
pub struct Drawn {
    pub name: String,
    pub rects: Vec<Rect>,
    pub polygons: Vec<Drawing>,
    pub placed: Vec<(String, i64, i64)>,
}

/// How a block's cell is filled: whether its fill is mirrored across its
/// axis, and across its middle row too (fill.rs's `Plan`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub mirrored: bool,
    pub across_middle: bool,
}

/// Of each block, by its name, the strips that its cell lists, a layout of
/// several frames' (`Geometry.strips`); a block that it doesn't name lists
/// none.
pub type Strips = BTreeMap<String, Vec<FillStrip>>;

/// The strip of the frame `frame`, from `x0` to `x1` nm, mirrored left to
/// right about x = `axis_x` nm where given, and top to bottom about y =
/// `twice_axis_y` / 2 nm where given.
#[must_use]
pub fn strip(
    frame: &str,
    x0: i64,
    x1: i64,
    axis_x: Option<i64>,
    twice_axis_y: Option<i64>,
) -> FillStrip {
    FillStrip {
        frame: frame.to_string(),
        x0,
        x1,
        axis_x,
        twice_axis_y,
        ..Default::default()
    }
}

/// A runfile that the environment names.
pub fn runfile(variable: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is not set"));
    runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// The PDK's name, as the environment gives it.
#[must_use]
pub fn pdk_name() -> String {
    std::env::var("PDK").expect("PDK is not set")
}

/// The PDK's descriptor.
#[must_use]
pub fn descriptor() -> Pdk {
    let bytes = std::fs::read(runfile("DESCRIPTOR")).expect("the descriptor");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

/// The PDK's fill tool configuration (`FillConfig`).
#[must_use]
pub fn fill_config() -> FillConfig {
    let bytes = std::fs::read(runfile("FILL_CONFIG")).expect("the fill config");
    FillConfig::decode_from_slice(&bytes).expect("the fill config decodes")
}

/// The PDK's layer of `name`, as GDS numbers it.
#[must_use]
pub fn gds_layer(pdk: &Pdk, name: &str) -> (u16, u16) {
    let found = (pdk.layout.layers.iter())
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("no layer {name}"));
    (found.gds.layer as u16, found.gds.datatype as u16)
}

/// `um`, micrometres, in nm.
#[must_use]
pub fn nm(um: f64) -> i64 {
    (um * 1000.0).round() as i64
}

/// `(x0, y0, x1, y1)`, in µm, in nm.
#[must_use]
pub fn nm_box(box_um: (f64, f64, f64, f64)) -> Box4 {
    (nm(box_um.0), nm(box_um.1), nm(box_um.2), nm(box_um.3))
}

fn element(kind: ElementKind) -> Element {
    Element {
        kind,
        flags: None,
        plex: None,
        properties: Vec::new(),
    }
}

/// The cells placed under `name`, at any depth, by their names.
fn under(drawn: &[Drawn], name: &str) -> BTreeSet<String> {
    let by_name: BTreeMap<&str, &Drawn> = drawn.iter().map(|d| (d.name.as_str(), d)).collect();
    let mut found = BTreeSet::new();
    let mut stack = vec![name.to_string()];
    while let Some(at) = stack.pop() {
        for (child, _, _) in &by_name[at.as_str()].placed {
            if found.insert(child.clone()) {
                stack.push(child.clone());
            }
        }
    }
    found
}

/// The GDS of `drawn`, `top` first, at 1 nm in µm and of the dates that
/// Ledare writes, as gds.py writes a library.
#[must_use]
pub fn drawn_gds(drawn: &[Drawn], top: &str) -> Vec<u8> {
    let mut ordered: Vec<&Drawn> = drawn.iter().filter(|d| d.name == top).collect();
    ordered.extend(drawn.iter().filter(|d| d.name != top));
    let structures = (ordered.iter())
        .map(|d| {
            let mut elements: Vec<Element> = (d.rects.iter())
                .map(|r| {
                    let (x0, y0, x1, y1) = r.corners;
                    let points = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
                        .into_iter()
                        .map(|(x, y)| Point {
                            x: i32::try_from(x).expect("a coordinate"),
                            y: i32::try_from(y).expect("a coordinate"),
                        })
                        .collect();
                    element(ElementKind::Boundary(Boundary {
                        layer: r.layer,
                        datatype: r.datatype,
                        points,
                    }))
                })
                .collect();
            elements.extend(d.polygons.iter().map(|((layer, datatype), points)| {
                let closed = (points.iter())
                    .chain(points.first())
                    .map(|&(x, y)| Point {
                        x: i32::try_from(x).expect("a coordinate"),
                        y: i32::try_from(y).expect("a coordinate"),
                    })
                    .collect();
                element(ElementKind::Boundary(Boundary {
                    layer: *layer,
                    datatype: *datatype,
                    points: closed,
                }))
            }));
            elements.extend(d.placed.iter().enumerate().map(|(k, (child, x, y))| {
                let mut placed = element(ElementKind::Reference(Reference {
                    structure: child.clone(),
                    transform: None,
                    origin: Point {
                        x: i32::try_from(*x).expect("a coordinate"),
                        y: i32::try_from(*y).expect("a coordinate"),
                    },
                    array: None,
                }));
                placed.properties = vec![Property {
                    attribute: 61,
                    value: format!("X{k}"),
                }];
                placed
            }));
            Structure {
                name: d.name.clone(),
                dates: gdstk_held::DATES,
                class: None,
                elements,
            }
        })
        .collect();
    Library {
        version: 600,
        dates: gdstk_held::DATES,
        name: "library".to_string(),
        options: Vec::new(),
        units: gds::Units {
            user_units_per_database_unit: gds::Real::from_f64(1e-3).expect("a real"),
            metres_per_database_unit: gds::Real::from_f64(1e-9).expect("a real"),
        },
        structures,
    }
    .write()
    .expect("the drawn library writes")
}

/// Cells and a circuit that state `planned`, each block's plan, as the fill
/// reads them: each block a cell that places the blocks under it and,
/// mirrored across its middle row, is drawn top to bottom; and a module that declares a symmetric pair where its plan is
/// mirrored.
#[must_use]
pub fn stated(drawn: &[Drawn], top: &str, planned: &BTreeMap<String, Plan>) -> (Cells, Package) {
    stated_with_strips(drawn, top, planned, &Strips::new())
}

/// Cells and a circuit as `stated` gives them, each block's cell listing its
/// `strips`.
#[must_use]
pub fn stated_with_strips(
    drawn: &[Drawn],
    top: &str,
    planned: &BTreeMap<String, Plan>,
    strips: &Strips,
) -> (Cells, Package) {
    let mut cells = Cells {
        top: top.to_string(),
        ..Default::default()
    };
    let mut package = Package {
        top: top.to_string(),
        ..Default::default()
    };
    for (name, plan) in planned {
        let children: Vec<String> = (under(drawn, name).into_iter())
            .filter(|child| planned.contains_key(child))
            .collect();
        let geometry = Geometry {
            placements: (children.iter().enumerate())
                .map(|(k, child)| Placement {
                    name: format!("X{k}"),
                    cell: child.clone(),
                    ..Default::default()
                })
                .collect(),
            top_to_bottom: plan.across_middle,
            strips: strips.get(name).cloned().unwrap_or_default(),
            ..Default::default()
        };
        cells.cells.push(cell_rust_proto::ledare::Cell {
            name: name.clone(),
            body: Some(cell::Body::Geometry(Box::new(geometry))),
            ..Default::default()
        });
        let mut netlist = Netlist::default();
        if plan.mirrored {
            netlist.intents.push(Intent {
                kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                    a: "L".to_string(),
                    b: "R".to_string(),
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        package.modules.push(Module {
            name: name.clone(),
            body: Some(module::Body::Netlist(Box::new(netlist))),
            ..Default::default()
        });
    }
    (cells, package)
}

/// A directory of the test's own, new, under Bazel's TEST_TMPDIR.
fn directory() -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = tempfile_in(&root);
    std::fs::create_dir_all(&made).expect("the test's directory");
    made
}

fn tempfile_in(root: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    root.join(format!("fill_{}", NEXT.fetch_add(1, Ordering::SeqCst)))
}

/// `drawn`, its top `top`, filled on the PDK by the fill's program, as
/// `planned` says, by the PDK's generators, read back by the crate `gds`;
/// the program's words where it fails.
///
/// # Errors
///
/// What the program wrote to stderr where it failed.
pub fn filled(
    drawn: &[Drawn],
    top: &str,
    planned: &BTreeMap<String, Plan>,
) -> Result<Library, String> {
    filled_with(drawn, top, planned).map(|(library, _)| library)
}

/// `drawn` filled as `filled` fills it, with what the fill removed of each
/// placement of a block's fill (fill_removed.proto), which the program
/// writes beside the GDS.
///
/// # Errors
///
/// What the program wrote to stderr where it failed.
pub fn filled_with(
    drawn: &[Drawn],
    top: &str,
    planned: &BTreeMap<String, Plan>,
) -> Result<(Library, FillRemoved), String> {
    filled_with_strips(drawn, top, planned, &Strips::new())
}

/// `drawn` filled as `filled_with` fills it, each block's cell listing its
/// `strips`.
///
/// # Errors
///
/// What the program wrote to stderr where it failed.
pub fn filled_with_strips(
    drawn: &[Drawn],
    top: &str,
    planned: &BTreeMap<String, Plan>,
    strips: &Strips,
) -> Result<(Library, FillRemoved), String> {
    let at = directory();
    let (cells, package) = stated_with_strips(drawn, top, planned, strips);
    std::fs::write(at.join("drawn.gds"), drawn_gds(drawn, top)).expect("the drawn GDS");
    std::fs::write(at.join("cells.binpb"), cells.encode_to_vec()).expect("the cells");
    std::fs::write(at.join("circuit.binpb"), package.encode_to_vec()).expect("the circuit");
    let done = Command::new(runfile("FILL_PROGRAM"))
        .arg(format!("--drawn={}", at.join("drawn.gds").display()))
        .arg(format!("--cells={}", at.join("cells.binpb").display()))
        .arg(format!("--circuit={}", at.join("circuit.binpb").display()))
        .arg(format!(
            "--pdk-manifest={}",
            runfile("PDK_MANIFEST").display()
        ))
        .arg(format!("--config={}", runfile("FILL_CONFIG").display()))
        .arg(format!("--klayout={}", runfile("KLAYOUT").display()))
        .arg(format!("--magic={}", runfile("MAGIC").display()))
        .arg(format!("--gds={}", at.join("out.gds").display()))
        .arg(format!("--removed={}", at.join("removed.binpb").display()))
        .output()
        .expect("the fill's program runs");
    if !done.status.success() {
        return Err(String::from_utf8_lossy(&done.stderr).into_owned());
    }
    let bytes = std::fs::read(at.join("out.gds")).expect("the filled GDS");
    let library = gds::read(&bytes).expect("the filled GDS reads");
    assert_eq!(
        gdstk_held::real(library.units.metres_per_database_unit),
        1e-9,
        "the filled GDS is of 1 nm"
    );
    let removed = FillRemoved::decode_from_slice(
        &std::fs::read(at.join("removed.binpb")).expect("what the fill removed"),
    )
    .expect("what the fill removed decodes");
    Ok((library, removed))
}

/// Which generator tools `filled_and_counted` passes to `fill_mirrored_program`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountTools {
    /// The real PDK generators.
    Real,
    /// Nonexistent binary paths (must remain a fatal error).
    Missing,
    /// An executable stub that prints a diagnostic to stderr and exits 1 (must
    /// degrade cleanly with a deterministic `comparison_error`).
    ExitingFail,
    /// An executable stub that exits 0 without writing `filled.gds` (must
    /// degrade cleanly with the "wrote no output GDS" sentence).
    AbsentOutput,
    /// An executable stub that points `filled.gds` into a directory without
    /// search permission and exits 0 (lookup via `try_exists` fails with
    /// `EACCES` and must remain a fatal error).
    UnreadableOutput,
    /// An executable stub that terminates itself with `SIGTERM` (must remain
    /// a fatal error so interrupted comparisons cannot be cached as degraded).
    Signalled,
    /// An executable stub that leaves an unremovable subdirectory inside its
    /// workdir, prints a diagnostic, and exits 1 (must still exit 0 with the
    /// degraded record while reporting the workdir cleanup error on stderr).
    ExitingFailUnremovable,
    /// Same as [`Self::ExitingFailUnremovable`], with `fill_mirrored_program`'s
    /// stderr connected to a closed pipe (broken pipe): best-effort stderr
    /// writes must never panic or turn exit 0 into 101.
    ExitingFailUnremovableBrokenPipe,
}

/// Output of `fill_mirrored_program` when it exits 0: decoded message, raw
/// serialized bytes (for determinism checks), and captured stderr diagnostics.
#[derive(Debug, Clone)]
pub struct CountOutput {
    pub record: FillMirrored,
    pub raw: Vec<u8>,
    pub stderr: String,
}

/// `drawn` filled as `filled_with` fills it, plus the separate counting action
/// (`fill_mirrored_program`) writing `FillMirrored` (fill_mirrored.proto).
///
/// # Errors
///
/// What `fill_program` or `fill_mirrored_program` wrote to stderr on failure.
pub fn filled_all(
    drawn: &[Drawn],
    top: &str,
    planned: &BTreeMap<String, Plan>,
) -> Result<(Library, FillRemoved, FillMirrored), String> {
    filled_all_with_strips(drawn, top, planned, &Strips::new())
}

/// `drawn` filled and counted as `filled_all` fills and counts it, each
/// block's cell listing its `strips`.
///
/// # Errors
///
/// What `fill_program` or `fill_mirrored_program` wrote to stderr on failure.
pub fn filled_all_with_strips(
    drawn: &[Drawn],
    top: &str,
    planned: &BTreeMap<String, Plan>,
    strips: &Strips,
) -> Result<(Library, FillRemoved, FillMirrored), String> {
    let (library, removed, mirrored) =
        filled_and_counted_with_strips(drawn, top, planned, CountTools::Real, strips)?;
    Ok((library, removed, mirrored?.record))
}

/// Like [`filled_all`], returning the separate counting action's outcome so a
/// test can inject missing or exiting-fail generator tools into
/// `fill_mirrored_program` alone and verify that `fill_program` still writes
/// the filled GDS.
///
/// # Errors
///
/// What `fill_program` wrote to stderr on failure.
pub fn filled_and_counted(
    drawn: &[Drawn],
    top: &str,
    planned: &BTreeMap<String, Plan>,
    count_tools: CountTools,
) -> Result<(Library, FillRemoved, Result<CountOutput, String>), String> {
    filled_and_counted_with_strips(drawn, top, planned, count_tools, &Strips::new())
}

/// `drawn` filled and counted as `filled_and_counted` fills and counts it,
/// each block's cell listing its `strips`.
///
/// # Errors
///
/// What `fill_program` wrote to stderr on failure.
pub fn filled_and_counted_with_strips(
    drawn: &[Drawn],
    top: &str,
    planned: &BTreeMap<String, Plan>,
    count_tools: CountTools,
    strips: &Strips,
) -> Result<(Library, FillRemoved, Result<CountOutput, String>), String> {
    let at = directory();
    let (cells, package) = stated_with_strips(drawn, top, planned, strips);
    std::fs::write(at.join("drawn.gds"), drawn_gds(drawn, top)).expect("the drawn GDS");
    std::fs::write(at.join("cells.binpb"), cells.encode_to_vec()).expect("the cells");
    std::fs::write(at.join("circuit.binpb"), package.encode_to_vec()).expect("the circuit");
    let done = Command::new(runfile("FILL_PROGRAM"))
        .arg(format!("--drawn={}", at.join("drawn.gds").display()))
        .arg(format!("--cells={}", at.join("cells.binpb").display()))
        .arg(format!("--circuit={}", at.join("circuit.binpb").display()))
        .arg(format!(
            "--pdk-manifest={}",
            runfile("PDK_MANIFEST").display()
        ))
        .arg(format!("--config={}", runfile("FILL_CONFIG").display()))
        .arg(format!("--klayout={}", runfile("KLAYOUT").display()))
        .arg(format!("--magic={}", runfile("MAGIC").display()))
        .arg(format!("--gds={}", at.join("out.gds").display()))
        .arg(format!("--removed={}", at.join("removed.binpb").display()))
        .output()
        .expect("the fill's program runs");
    if !done.status.success() {
        return Err(String::from_utf8_lossy(&done.stderr).into_owned());
    }
    let bytes = std::fs::read(at.join("out.gds")).expect("the filled GDS");
    let library = gds::read(&bytes).expect("the filled GDS reads");
    assert_eq!(
        gdstk_held::real(library.units.metres_per_database_unit),
        1e-9,
        "the filled GDS is of 1 nm"
    );
    let removed = FillRemoved::decode_from_slice(
        &std::fs::read(at.join("removed.binpb")).expect("what the fill removed"),
    )
    .expect("what the fill removed decodes");
    use std::os::unix::fs::PermissionsExt;
    let write_stub = |name: &str, body: &str| -> PathBuf {
        let stub = at.join(name);
        std::fs::write(&stub, body).expect("write stub tool");
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755))
            .expect("chmod stub tool");
        stub
    };
    let mut locked_dir: Option<PathBuf> = None;
    let mut custom_tmpdir: Option<PathBuf> = None;
    let (klayout, magic) = match count_tools {
        CountTools::Real => (runfile("KLAYOUT"), runfile("MAGIC")),
        CountTools::Missing => (at.join("no-such-klayout"), at.join("no-such-magic")),
        CountTools::ExitingFail => {
            let stub = write_stub(
                "fail_tool.sh",
                "#!/bin/sh\necho 'injected generator failure' >&2\nexit 1\n",
            );
            (stub.clone(), stub)
        }
        CountTools::AbsentOutput => {
            let stub = write_stub("absent_tool.sh", "#!/bin/sh\nexit 0\n");
            (stub.clone(), stub)
        }
        CountTools::UnreadableOutput => {
            let locked = at.join("locked");
            std::fs::create_dir_all(&locked).expect("make locked dir");
            std::fs::write(locked.join("out.gds"), b"").expect("write target");
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000))
                .expect("lock dir");
            let target = locked.join("out.gds");
            let stub = write_stub(
                "unreadable_tool.sh",
                &format!(
                    "#!/bin/sh\nln -s '{}' filled.gds\nexit 0\n",
                    target.display()
                ),
            );
            locked_dir = Some(locked);
            (stub.clone(), stub)
        }
        CountTools::Signalled => {
            let stub = write_stub("signalled_tool.sh", "#!/bin/sh\nkill -TERM $$\n");
            (stub.clone(), stub)
        }
        CountTools::ExitingFailUnremovable | CountTools::ExitingFailUnremovableBrokenPipe => {
            let scratch_tmp = at.join("tmp");
            std::fs::create_dir_all(&scratch_tmp).expect("make scratch tmpdir");
            custom_tmpdir = Some(scratch_tmp);
            let stub = write_stub(
                "unremovable_tool.sh",
                "#!/bin/sh\nmkdir -p stuck\ntouch stuck/file\nchmod 000 stuck\necho 'injected generator failure' >&2\nexit 1\n",
            );
            (stub.clone(), stub)
        }
    };
    let mut cmd = Command::new(runfile("FILL_MIRRORED_PROGRAM"));
    cmd.arg(format!("--drawn={}", at.join("drawn.gds").display()))
        .arg(format!("--filled={}", at.join("out.gds").display()))
        .arg(format!("--cells={}", at.join("cells.binpb").display()))
        .arg(format!("--circuit={}", at.join("circuit.binpb").display()))
        .arg(format!(
            "--pdk-manifest={}",
            runfile("PDK_MANIFEST").display()
        ))
        .arg(format!("--config={}", runfile("FILL_CONFIG").display()))
        .arg(format!("--klayout={}", klayout.display()))
        .arg(format!("--magic={}", magic.display()))
        .arg(format!(
            "--mirrored={}",
            at.join("mirrored.binpb").display()
        ));
    if let Some(dir) = &custom_tmpdir {
        cmd.env("TMPDIR", dir);
    }
    let count_done = if count_tools == CountTools::ExitingFailUnremovableBrokenPipe {
        let (rx, tx) = std::io::pipe().expect("pipe for broken stderr");
        drop(rx);
        cmd.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::from(tx))
            .spawn()
            .expect("the mirrored-fill count program spawns")
            .wait_with_output()
            .expect("the mirrored-fill count program finishes")
    } else {
        cmd.output().expect("the mirrored-fill count program runs")
    };
    if let Some(locked) = locked_dir {
        let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700));
    }
    if let Some(dir) = custom_tmpdir {
        // Restore permissions recursively so TEST_TMPDIR cleanup succeeds.
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700));
            for entry in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                }
            }
        }
    }
    let stderr = String::from_utf8_lossy(&count_done.stderr).into_owned();
    let mirrored = if count_done.status.success() {
        let raw = std::fs::read(at.join("mirrored.binpb")).expect("mirrored fill counts");
        let record = FillMirrored::decode_from_slice(&raw).expect("mirrored fill counts decode");
        Ok(CountOutput {
            record,
            raw,
            stderr,
        })
    } else {
        Err(stderr)
    };
    Ok((library, removed, mirrored))
}

/// The cell of `library` named `name` exactly, the one of that name.
#[must_use]
pub fn cell<'l>(library: &'l Library, name: &str) -> &'l Structure {
    let found: Vec<&Structure> = (library.structures.iter())
        .filter(|s| s.name == name)
        .collect();
    assert_eq!(found.len(), 1, "cells named {name}");
    found[0]
}

/// The cell that holds `name`'s own fill and marks, `<name>_fill`, as
/// extraction reads it by that name.
#[must_use]
pub fn holder<'l>(library: &'l Library, name: &str) -> &'l Structure {
    cell(library, &format!("{name}_fill"))
}

/// Each polygon of `structure`'s own, a boundary or a box: its layer, its
/// datatype and its bounding box, in nm.
#[must_use]
pub fn polygons(structure: &Structure) -> Vec<Rect> {
    (structure.elements.iter())
        .filter_map(|e| {
            let (layer, datatype, points) = match &e.kind {
                ElementKind::Boundary(b) => (b.layer, b.datatype, &b.points),
                ElementKind::Box(b) => (b.layer, b.box_type, &b.points),
                _ => return None,
            };
            let xs = points.iter().map(|p| i64::from(p.x));
            let ys = points.iter().map(|p| i64::from(p.y));
            Some(Rect {
                layer,
                datatype,
                corners: (
                    xs.clone().min().expect("a point"),
                    ys.clone().min().expect("a point"),
                    xs.max().expect("a point"),
                    ys.max().expect("a point"),
                ),
            })
        })
        .collect()
}
