// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `fill`: its pieces, and a fill of a library by a fake
// generator, whose output the test gives. fill_generators_test.rs and
// fill_pattern_test.rs hold the program on the PDKs' own generators.

use super::*;
use cell_rust_proto::ledare::Placement;
use circuit_rust_proto::ledare::{Intent, Module, Netlist, SymmetryPair, intent};
use config_rust_proto::ledare::toolbox::fill::{KlayoutFill, MagicKeepOut, Variable};
use fill_removed_rust_proto::ledare::fill::{ArrayMember, PathStep};
use pdk_rust_proto::ledare::{FillMark, GdsLayer, Layer, LayoutRules};
use std::os::unix::fs::PermissionsExt;

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

fn element(kind: ElementKind) -> Element {
    Element {
        kind,
        flags: None,
        plex: None,
        properties: Vec::new(),
    }
}

fn square(layer: u16, datatype: u16, x0: i32, y0: i32, x1: i32, y1: i32) -> Element {
    element(ElementKind::Boundary(Boundary {
        layer,
        datatype,
        points: [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
            .into_iter()
            .map(|(x, y)| Point { x, y })
            .collect(),
    }))
}

fn placed(structure: &str, x: i32, y: i32, transform: Option<gds::Transform>) -> Element {
    element(ElementKind::Reference(Reference {
        structure: structure.to_string(),
        transform,
        origin: Point { x, y },
        array: None,
    }))
}

fn structure(name: &str, elements: Vec<Element>) -> Structure {
    Structure {
        name: name.to_string(),
        dates: DATES,
        class: None,
        elements,
    }
}

/// The layer 1/0, which the tests' squares are on.
fn ones() -> BTreeSet<(u16, u16)> {
    BTreeSet::from([(1, 0)])
}

/// A library of `structures` at 1 nm, as Ledare writes one.
fn library(structures: Vec<Structure>) -> Library {
    Library {
        version: 600,
        dates: DATES,
        name: "library".to_string(),
        options: Vec::new(),
        units: gds::Units {
            user_units_per_database_unit: gds::Real::from_f64(1e-3).unwrap(),
            metres_per_database_unit: gds::Real::from_f64(1e-9).unwrap(),
        },
        structures,
    }
}

#[test]
fn a_polygon_is_keyed_from_its_lowest_left_anticlockwise() {
    let square = [(10, 0), (10, 10), (0, 10), (0, 0)];
    assert_eq!(canonical(&square), [(0, 0), (10, 0), (10, 10), (0, 10)]);
    let clockwise = [(0, 0), (0, 10), (10, 10), (10, 0)];
    assert_eq!(canonical(&clockwise), [(0, 0), (10, 0), (10, 10), (0, 10)]);
    // The leftmost of the lowest x's, then the lowest y: (0, 0) of an L.
    let ell = [(5, 5), (0, 5), (0, 0), (10, 0), (10, 2), (5, 2)];
    assert_eq!(canonical(&ell)[0], (0, 0));
    assert_eq!(canonical(&[]), Vec::<(i64, i64)>::new());
}

#[test]
fn the_frame_less_what_is_allowed() {
    let frame = (0, 0, 100, 100);
    assert_eq!(
        outside(frame, Some((10, 20, 30, 40))),
        [
            (0, 0, 100, 20),
            (0, 40, 100, 100),
            (0, 20, 10, 40),
            (30, 20, 100, 40)
        ]
    );
    // Nothing allowed, or nothing of area: the frame.
    assert_eq!(outside(frame, None), [frame]);
    assert_eq!(outside(frame, Some((30, 20, 10, 40))), [frame]);
}

fn mark(name: &str, layer: i32, keeps: &[&str], stripped: bool) -> FillMark {
    FillMark {
        gds: GdsLayer {
            layer,
            datatype: 5,
            ..Default::default()
        }
        .into(),
        name: name.to_string(),
        stripped,
        keeps: keeps.iter().map(|k| k.to_string()).collect(),
        ..Default::default()
    }
}

fn klayout_config() -> FillConfig {
    FillConfig {
        generator: Some(generator::Generator::Klayout(Box::new(KlayoutFill {
            script: "fill.rb".to_string(),
            variables: vec![Variable {
                name: "no_scribe_line".to_string(),
                value: "true".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn spec(marks: Vec<FillMark>) -> Fill {
    Fill {
        layers: vec![FillLayer {
            gds: GdsLayer {
                layer: 34,
                datatype: 4,
                ..Default::default()
            }
            .into(),
            layer: "m1".to_string(),
            block: GdsLayer {
                layer: 34,
                datatype: 5,
                ..Default::default()
            }
            .into(),
            edge_nm: 100,
            space_nm: 50,
            ..Default::default()
        }],
        marks,
        ..Default::default()
    }
}

#[test]
fn blocks_are_filled_deepest_first_then_by_name() {
    // A places B and C; B places C and D: C and D at depth 2, B at 1.
    let library = library(vec![
        structure("A", vec![placed("B", 0, 0, None), placed("C", 0, 0, None)]),
        structure("B", vec![placed("D", 0, 0, None), placed("C", 0, 0, None)]),
        structure("C", vec![square(1, 0, 0, 0, 1, 1)]),
        structure("D", vec![square(1, 0, 0, 0, 1, 1)]),
    ]);
    let blocks: BTreeSet<&str> = ["B", "C", "D"].into_iter().collect();
    assert_eq!(
        bottom_up(&library, "A", &blocks, "a.gds").unwrap(),
        ["C", "D", "B", "A"]
    );
    // A cell that isn't a block is none of the order, though it is placed.
    let only: BTreeSet<&str> = ["B"].into_iter().collect();
    assert_eq!(
        bottom_up(&library, "A", &only, "a.gds").unwrap(),
        ["B", "A"]
    );
}

#[test]
fn placements_turn_reflect_and_repeat_as_gds_means_them() {
    let turned = gds::Transform {
        flags: gds::Transform::REFLECTED,
        magnification: None,
        angle: Some(gds::Real::from_f64(90.0).unwrap()),
    };
    let mut arrayed = placed("C", 100, 0, None);
    if let ElementKind::Reference(r) = &mut arrayed.kind {
        r.array = Some(gds::Array {
            columns: 2,
            rows: 1,
            columns_end: Point { x: 120, y: 0 },
            rows_end: Point { x: 100, y: 5 },
        });
    }
    let drawn = library(vec![
        structure("A", vec![placed("C", 10, 20, Some(turned)), arrayed]),
        structure("C", vec![square(1, 0, 0, 0, 2, 1)]),
    ]);
    let mut found: Vec<Vec<(i64, i64)>> = flat(&drawn, "A", Some(&ones()))
        .unwrap()
        .into_iter()
        .map(|(_, _, points)| canonical(&points))
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            // (x, y) reflected to (x, -y), turned to (y, x), at (10, 20).
            vec![(10, 20), (11, 20), (11, 22), (10, 22)],
            vec![(100, 0), (102, 0), (102, 1), (100, 1)],
            vec![(110, 0), (112, 0), (112, 1), (110, 1)],
        ]
    );
    assert_eq!(bounding_box(&drawn, "A").unwrap(), Some((10, 0, 112, 22)));
    assert_eq!(
        bounding_box(&library(vec![structure("E", vec![])]), "E").unwrap(),
        None
    );
}

#[test]
fn a_placement_magnified_or_turned_off_the_quarters_is_refused() {
    let magnified = gds::Transform {
        flags: 0,
        magnification: Some(gds::Real::from_f64(2.0).unwrap()),
        angle: None,
    };
    let library = library(vec![
        structure("A", vec![placed("C", 0, 0, Some(magnified))]),
        structure("C", vec![square(1, 0, 0, 0, 2, 1)]),
    ]);
    assert!(flat(&library, "A", Some(&ones())).is_err());
    assert!(bounding_box(&library, "A").is_err());
}

#[test]
fn a_turn_but_those_that_ledare_writes_is_refused() {
    // A turn that Ledare doesn't write, even a multiple of 90 degrees, whose
    // sine and cosine gdstk takes in radians: refused in its words.
    for degrees in [45.0, -90.0, 360.0, 450.0, 360.0 * 2f64.powi(52)] {
        let turned = gds::Transform {
            flags: 0,
            magnification: None,
            angle: Some(gds::Real::from_f64(degrees).unwrap()),
        };
        let library = library(vec![
            structure("A", vec![placed("C", 0, 0, Some(turned))]),
            structure("C", vec![square(1, 0, 0, 0, 2, 1)]),
        ]);
        assert_eq!(
            flat(&library, "A", Some(&ones())),
            Err(FillError(format!(
                "A places a cell magnified 1 and turned {degrees} degrees, which the fill doesn't \
                 read: it reads a magnification of 1 and a turn of 0, 90, 180 or 270 degrees, as \
                 Ledare writes them"
            )))
        );
        assert!(bounding_box(&library, "A").is_err());
    }
    for degrees in [0.0, 90.0, 180.0, 270.0] {
        let turned = gds::Transform {
            flags: 0,
            magnification: None,
            angle: Some(gds::Real::from_f64(degrees).unwrap()),
        };
        let library = library(vec![
            structure("A", vec![placed("C", 0, 0, Some(turned))]),
            structure("C", vec![square(1, 0, 0, 0, 2, 1)]),
        ]);
        assert!(flat(&library, "A", Some(&ones())).is_ok());
    }
}

/// The circuit of `cells`' top, `t`, with a symmetric pair where `pair`.
fn package(pair: bool) -> Package {
    let mut netlist = Netlist::default();
    if pair {
        netlist.intents.push(Intent {
            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "M1".to_string(),
                b: "M2".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    Package {
        modules: vec![Module {
            name: "t".to_string(),
            body: Some(module::Body::Netlist(Box::new(netlist))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn cell(name: &str, geometry: Geometry) -> Cell {
    Cell {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    }
}

#[test]
fn a_plan_of_each_block_that_the_top_places() {
    let top = Geometry {
        placements: vec![Placement {
            name: "X1".to_string(),
            cell: "child".to_string(),
            ..Default::default()
        }],
        top_to_bottom: true,
        ..Default::default()
    };
    let cells = Cells {
        cells: vec![
            cell("t", top),
            cell("child", Geometry::default()),
            cell("unplaced", Geometry::default()),
        ],
        top: "t".to_string(),
        ..Default::default()
    };
    let planned = plans(&cells, &package(true), true).unwrap();
    assert_eq!(planned.keys().collect::<Vec<_>>(), ["child", "t"]);
    assert_eq!(
        planned["t"],
        Plan {
            mirrored: true,
            across_middle: true,
            ..Plan::default()
        }
    );
    assert_eq!(planned["child"], Plan::default());
    // Where the PDK mirrors nothing, or the schematic declares no image.
    assert!(!plans(&cells, &package(true), false).unwrap()["t"].mirrored);
    assert!(!plans(&cells, &package(false), true).unwrap()["t"].mirrored);
}

#[test]
fn the_fill_style_keeps_its_passes_and_its_obstructions_take_their_neighbours() {
    let root = directory("tech");
    std::fs::write(
        root.join("m.tech"),
        "tech\nstyle other\n templayer x\nend\nstyle wafflefill(variant)\n templayer fomfill_pass1 \
         diff\n slots 0 1 2\n templayer fomfill_coarse diff\n slots 0 1\n templayer obstruct \
         ALLM1\n layer FOMFILL fomfill_pass1,fomfill_coarse\n or fomfill_coarse\nend\n",
    )
    .unwrap();
    let style = MagicFill {
        tech: "m.tech".to_string(),
        style: "wafflefill()".to_string(),
        passes: vec!["fomfill_pass1".to_string()],
        keep_outs: vec![MagicKeepOut {
            r#type: "ALLM1".to_string(),
            also: vec!["ALLLI".to_string(), "ALLM2".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let workdir = directory("tech_run");
    let copied = magic_tech(&root, &style, &workdir).unwrap();
    assert_eq!(copied, workdir.join("m.tech"));
    assert_eq!(
        std::fs::read_to_string(&copied).unwrap(),
        "tech\nstyle other\n templayer x\nend\nstyle wafflefill(variant)\n templayer \
         ledare_none\n templayer fomfill_pass1 diff\n slots 0 1 2\n templayer fomfill_coarse \
         diff\n slots 0 1\n templayer obstruct ALLM1,ALLLI,ALLM2\n layer FOMFILL \
         fomfill_pass1\n# or fomfill_coarse\nend\n"
    );
    let missing = MagicFill {
        passes: vec!["met9fill".to_string()],
        ..style.clone()
    };
    assert_eq!(
        magic_tech(&root, &missing, &workdir),
        Err(FillError(
            "m.tech's wafflefill() has no fill pass met9fill".to_string()
        ))
    );
    let unstyled = MagicFill {
        style: "none()".to_string(),
        ..style
    };
    assert_eq!(
        magic_tech(&root, &unstyled, &workdir),
        Err(FillError("m.tech has no style none".to_string()))
    );
}

/// A fake KLayout: it writes the library at `filled` beside it as the
/// output that the script was given (`-v output=<path>`), and records
/// its arguments in `seen`.
fn fake_klayout(at: &Path, filled: &Path) -> PathBuf {
    let tool = at.join("klayout");
    std::fs::write(
        &tool,
        format!(
            "#!/bin/sh\necho \"$@\" > {seen}\nfor a in \"$@\"; do case \"$a\" in output=*) cp {filled} \
             \"${{a#output=}}\";; esac; done\n",
            seen = at.join("seen").display(),
            filled = filled.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    tool
}

#[test]
fn a_fill_holds_the_generators_squares_and_the_marks_after_the_drawn_cells() {
    let at = directory("fill");
    // The drawn: t places child; each a square of m1.
    let drawn = library(vec![
        structure("child", vec![square(34, 0, 0, 0, 1000, 1000)]),
        structure(
            "t",
            vec![square(34, 0, 0, 0, 3000, 2000), placed("child", 0, 0, None)],
        ),
    ]);
    // What the generator writes of every cell: what it read on the fill
    // layer, the child's fill once placed, and a square of its own.
    let generated = library(vec![structure(
        "ledare_fill_run",
        vec![
            square(34, 4, 200, 200, 400, 400),
            square(34, 4, 2000, 1000, 2200, 1200),
        ],
    )]);
    let filled_gds = at.join("generated.gds");
    std::fs::write(&filled_gds, generated.write().unwrap()).unwrap();
    let tool = fake_klayout(&at, &filled_gds);
    let pdk = Pdk {
        name: "gf180mcuD".to_string(),
        verification: pdk_rust_proto::ledare::Verification {
            fill: spec(vec![
                mark("Metal1_BLK", 34, &["m1"], false),
                mark("COMP_BLK", 22, &[], true),
            ])
            .into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let planned: BTreeMap<String, Plan> = [("child", Plan::default()), ("t", Plan::default())]
        .into_iter()
        .map(|(name, plan)| (name.to_string(), plan))
        .collect();
    let tools = Tools {
        klayout: tool,
        magic: PathBuf::from("/no/magic"),
    };
    let places = Places {
        workdir: at.join("work"),
        pdk_root: at.clone(),
        runfiles: Vec::new(),
    };
    let filled = fill(
        &drawn.write().unwrap(),
        "t.gds",
        &pdk,
        &klayout_config(),
        &tools,
        &planned,
        &places,
    )
    .unwrap();
    let bytes = filled.gds;
    let written = gds::read(&bytes).unwrap();
    let names: Vec<&str> = written.structures.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["child", "t", "child_fill", "t_fill"]);
    // The top's cell places its fill last, and the child's none; the top's
    // fill places the child's where the top places the child.
    let references = |name: &str| -> Vec<(String, Point)> {
        (written
            .structures
            .iter()
            .find(|s| s.name == name)
            .unwrap()
            .elements
            .iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Reference(r) => Some((r.structure.clone(), r.origin)),
            _ => None,
        })
        .collect()
    };
    let origin = Point { x: 0, y: 0 };
    assert_eq!(references("child"), []);
    assert_eq!(
        references("t"),
        [
            ("child".to_string(), origin),
            ("t_fill".to_string(), origin)
        ]
    );
    assert_eq!(references("t_fill"), [("child_fill".to_string(), origin)]);
    // A placement that names no instance by its cell, its fill whole.
    assert_eq!(
        filled.removed.placements,
        [PlacedFill {
            path: vec![step("child", None)],
            cell: "child".to_string(),
            fill_cell: "child_fill".to_string(),
            ..Default::default()
        }]
    );
    let layers = |name: &str| -> Vec<(u16, u16, Vec<Point>)> {
        (written
            .structures
            .iter()
            .find(|s| s.name == name)
            .unwrap()
            .elements
            .iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Boundary(b) => Some((b.layer, b.datatype, b.points.clone())),
            _ => None,
        })
        .collect()
    };
    let points = |p: &[(i32, i32)]| p.iter().map(|&(x, y)| Point { x, y }).collect::<Vec<_>>();
    // The child's: both squares, the generator's own; its marks, the
    // stripped one taken off.
    assert_eq!(
        layers("child_fill"),
        [
            (
                34,
                4,
                points(&[(200, 200), (400, 200), (400, 400), (200, 400), (200, 200)])
            ),
            (
                34,
                4,
                points(&[
                    (2000, 1000),
                    (2200, 1000),
                    (2200, 1200),
                    (2000, 1200),
                    (2000, 1000)
                ])
            ),
            (
                34,
                5,
                points(&[(0, 0), (1000, 0), (1000, 1000), (0, 1000), (0, 0)])
            ),
        ]
    );
    // The top's: none, as each square stood in its child's fill already;
    // both marks, over its box.
    assert_eq!(
        layers("t_fill"),
        [
            (
                34,
                5,
                points(&[(0, 0), (3000, 0), (3000, 2000), (0, 2000), (0, 0)])
            ),
            (
                22,
                5,
                points(&[(0, 0), (3000, 0), (3000, 2000), (0, 2000), (0, 0)])
            ),
        ]
    );
    let seen = std::fs::read_to_string(at.join("seen")).unwrap();
    assert!(seen.contains("-v no_scribe_line=true"), "{seen}");
    assert!(seen.contains("-v threads=1"), "{seen}");
}

#[test]
fn a_pdk_without_a_generator_and_a_layout_of_two_tops_are_refused() {
    let at = directory("refused");
    let pdk = Pdk {
        name: "none".to_string(),
        ..Default::default()
    };
    let tools = Tools {
        klayout: PathBuf::from("/no/klayout"),
        magic: PathBuf::from("/no/magic"),
    };
    let places = Places {
        workdir: at.join("work"),
        pdk_root: at.clone(),
        runfiles: Vec::new(),
    };
    let drawn = library(vec![structure("a", vec![]), structure("b", vec![])]);
    let bytes = drawn.write().unwrap();
    assert_eq!(
        fill(
            &bytes,
            "x.gds",
            &pdk,
            &FillConfig::default(),
            &tools,
            &BTreeMap::new(),
            &places
        ),
        Err(Failure::Fill(FillError(
            "FillConfig names no fill generator".to_string()
        )))
    );
    let with_fill = Pdk {
        verification: pdk_rust_proto::ledare::Verification {
            fill: spec(vec![]).into(),
            ..Default::default()
        }
        .into(),
        ..pdk
    };
    assert_eq!(
        fill(
            &bytes,
            "x.gds",
            &with_fill,
            &klayout_config(),
            &tools,
            &BTreeMap::new(),
            &places
        ),
        Err(Failure::Fill(FillError(
            "x.gds must have one top cell".to_string()
        )))
    );
}

/// `drawn`, its top `t` alone a block, filled on a PDK of the tests' fill
/// (`spec`), its marks a kept one and a stripped one, by a fake KLayout
/// that writes `generated` (`fake_klayout`), or by `klayout` where given,
/// in a new directory `name`.
fn filled_by(
    name: &str,
    drawn: &[u8],
    generated: &Library,
    klayout: Option<PathBuf>,
    edge_nm: i64,
) -> Result<Vec<u8>, Failure> {
    let at = directory(name);
    let filled_gds = at.join("generated.gds");
    std::fs::write(&filled_gds, generated.write().unwrap()).unwrap();
    let tool = klayout.unwrap_or_else(|| fake_klayout(&at, &filled_gds));
    filled_in(&at, drawn, tool, edge_nm)
}

/// `drawn` filled as `filled_by` fills it, by the KLayout `tool`, in the
/// working directory `work` in `at`, which may hold an earlier run's.
fn filled_in(at: &Path, drawn: &[u8], tool: PathBuf, edge_nm: i64) -> Result<Vec<u8>, Failure> {
    let mut fill_spec = spec(vec![
        mark("Metal1_BLK", 34, &["m1"], false),
        mark("COMP_BLK", 22, &[], true),
    ]);
    fill_spec.layers[0].edge_nm = edge_nm;
    let pdk = Pdk {
        name: "gf180mcuD".to_string(),
        verification: pdk_rust_proto::ledare::Verification {
            fill: fill_spec.into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let planned = BTreeMap::from([("t".to_string(), Plan::default())]);
    let tools = Tools {
        klayout: tool,
        magic: PathBuf::from("/no/magic"),
    };
    let places = Places {
        workdir: at.join("work"),
        pdk_root: at.to_path_buf(),
        runfiles: Vec::new(),
    };
    fill(
        drawn,
        "t.gds",
        &pdk,
        &klayout_config(),
        &tools,
        &planned,
        &places,
    )
    .map(|filled| filled.gds)
}

#[test]
fn a_generator_that_writes_nothing_where_a_fill_was_left_is_refused() {
    let drawn = library(vec![structure(
        "t",
        vec![square(1, 0, 1000, 1000, 16_000, 16_000)],
    )])
    .write()
    .unwrap();
    filled_by("again", &drawn, &nothing(), None, 100).expect("filled");
    let at = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("again");
    let left = at.join("work/0/filled.gds");
    assert!(left.exists(), "{}", left.display());
    // The same working directory again, by a generator that exits
    // successfully but writes nothing: the fill that the first run left
    // isn't read as the second's.
    let silent = at.join("silent");
    std::fs::write(&silent, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&silent, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        filled_in(&at, &drawn, silent, 100),
        Err(Failure::Fill(FillError(format!(
            "gf180mcuD's fill of t wrote nothing; see {}",
            at.join("work/0").display()
        ))))
    );
    assert!(!left.exists(), "{}", left.display());
}

/// What a generator writes of nothing: its runner, empty.
fn nothing() -> Library {
    library(vec![structure("ledare_fill_run", vec![])])
}

fn label(x: i32, y: i32) -> Element {
    element(ElementKind::Text(Text {
        layer: 255,
        text_type: 255,
        presentation: Some(0),
        path_type: None,
        width: None,
        transform: None,
        position: Point { x, y },
        string: "only".to_string(),
    }))
}

/// The boundaries of the structure `name` of the GDS `bytes`.
fn boundaries(bytes: &[u8], name: &str) -> Vec<(u16, u16, Vec<Point>)> {
    let written = gds::read(bytes).unwrap();
    (written
        .structures
        .iter()
        .find(|s| s.name == name)
        .unwrap()
        .elements
        .iter())
    .filter_map(|e| match &e.kind {
        ElementKind::Boundary(b) => Some((b.layer, b.datatype, b.points.clone())),
        _ => None,
    })
    .collect()
}

#[test]
fn a_cells_box_takes_its_labels_as_gdstks_does() {
    // A label alone, and one beyond the cell's shapes, of a placed cell.
    let alone = library(vec![structure("t", vec![label(15_000, 20_000)])]);
    assert_eq!(
        bounding_box(&alone, "t").unwrap(),
        Some((15_000, 20_000, 15_000, 20_000))
    );
    let turned = gds::Transform {
        flags: 0,
        magnification: None,
        angle: Some(gds::Real::from_f64(90.0).unwrap()),
    };
    let placing = library(vec![
        structure("c", vec![square(1, 0, 0, 0, 10, 10), label(30, 5)]),
        structure("t", vec![placed("c", 100, 0, Some(turned))]),
    ]);
    // (x, y) turned to (-y, x), at (100, 0).
    assert_eq!(bounding_box(&placing, "t").unwrap(), Some((90, 0, 100, 30)));
    // A top of a label alone is filled, and marked at its point, as gdstk's
    // box gives it.
    let bytes = filled_by("label", &alone.write().unwrap(), &nothing(), None, 100).unwrap();
    let point = |x, y| Point { x, y };
    let at_point = vec![point(15_000, 20_000); 5];
    assert_eq!(
        boundaries(&bytes, "t_fill"),
        [(34, 5, at_point.clone()), (22, 5, at_point)]
    );
}

#[test]
fn an_arrays_box_is_its_corners_not_its_placements() {
    // A billion placements, bounded as their corners bound them.
    let mut arrayed = placed("c", 0, 0, None);
    if let ElementKind::Reference(r) = &mut arrayed.kind {
        r.array = Some(gds::Array {
            columns: i16::MAX,
            rows: i16::MAX,
            columns_end: Point {
                x: 20 * i32::from(i16::MAX),
                y: 0,
            },
            rows_end: Point {
                x: 0,
                y: 30 * i32::from(i16::MAX),
            },
        });
    }
    let drawn = library(vec![
        structure("c", vec![square(1, 0, 0, 0, 15, 15)]),
        structure("t", vec![arrayed]),
    ]);
    let last = |pitch: i64| pitch * (i64::from(i16::MAX) - 1) + 15;
    assert_eq!(
        bounding_box(&drawn, "t").unwrap(),
        Some((0, 0, last(20), last(30)))
    );
}

#[test]
fn a_drawn_gds_of_another_unit_than_1_nm_is_refused() {
    let mut drawn = library(vec![structure("t", vec![square(1, 0, 0, 0, 10, 10)])]);
    drawn.units = gds::Units {
        user_units_per_database_unit: gds::Real::from_f64(2e-3).unwrap(),
        metres_per_database_unit: gds::Real::from_f64(2e-9).unwrap(),
    };
    assert_eq!(
        filled_by("units", &drawn.write().unwrap(), &nothing(), None, 100),
        Err(Failure::Fill(FillError(
            "t.gds is of 0.000000002 m a unit, where the fill reads a GDS of 1 nm, as Ledare \
             writes one"
                .to_string()
        )))
    );
}

#[test]
fn the_drawn_gds_is_written_as_gdstk_wrote_it() {
    let mut drawn = library(vec![structure("t", vec![])]);
    drawn.version = 5;
    drawn.options = vec![gds::Record {
        record_type: 0x22,
        data_type: 2,
        payload: vec![0, 3],
    }];
    let property = |attribute: i16, value: &str| gds::Property {
        attribute,
        value: value.to_string(),
    };
    let mut flagged = square(1, 0, 0, 0, 10, 10);
    flagged.flags = Some(2);
    flagged.plex = Some(7);
    flagged.properties = vec![property(1, "a"), property(2, "b"), property(1, "c")];
    let open = element(ElementKind::Boundary(Boundary {
        layer: 1,
        datatype: 0,
        points: [(0, 0), (5, 0), (5, 5)]
            .into_iter()
            .map(|(x, y)| Point { x, y })
            .collect(),
    }));
    let boxed = element(ElementKind::Box(gds::BoxElement {
        layer: 2,
        box_type: 3,
        points: [(0, 0), (4, 0), (4, 4), (0, 4), (0, 0)]
            .into_iter()
            .map(|(x, y)| Point { x, y })
            .collect(),
    }));
    let node = element(ElementKind::Node(gds::Node {
        layer: 4,
        node_type: 0,
        points: vec![Point { x: 0, y: 0 }],
    }));
    let mut fonted = label(1, 2);
    if let ElementKind::Text(text) = &mut fonted.kind {
        text.presentation = Some(0x0025);
        text.path_type = Some(1);
        text.width = Some(10);
        text.transform = Some(gds::Transform {
            flags: gds::Transform::REFLECTED | gds::Transform::ABSOLUTE_ANGLE,
            magnification: None,
            angle: None,
        });
    }
    drawn.structures[0].class = Some(1);
    drawn.structures[0].elements =
        vec![placed("c", 0, 0, None), fonted, flagged, node, open, boxed];
    drawn.structures.insert(0, structure("c", vec![]));
    let written = as_gdstk_wrote(drawn, "t.gds").unwrap();
    assert_eq!((written.version, written.options.len()), (600, 0));
    assert_eq!(written.units, units());
    let t = &written.structures[1];
    assert_eq!(t.class, None);
    let closed = |p: &[(i32, i32)]| {
        p.iter()
            .chain(p.first())
            .map(|&(x, y)| Point { x, y })
            .collect::<Vec<_>>()
    };
    let mut kept = square(1, 0, 0, 0, 10, 10);
    kept.properties = vec![property(2, "b"), property(1, "c")];
    let mut text = label(1, 2);
    if let ElementKind::Text(held) = &mut text.kind {
        held.presentation = Some(0x0005);
        held.transform = Some(gds::Transform {
            flags: gds::Transform::REFLECTED,
            magnification: None,
            angle: None,
        });
    }
    // Its polygons, then its labels, then its references.
    assert_eq!(
        t.elements,
        [
            kept,
            element(ElementKind::Boundary(Boundary {
                layer: 1,
                datatype: 0,
                points: closed(&[(0, 0), (5, 0), (5, 5)]),
            })),
            element(ElementKind::Boundary(Boundary {
                layer: 2,
                datatype: 3,
                points: closed(&[(0, 0), (4, 0), (4, 4), (0, 4)]),
            })),
            text,
            placed("c", 0, 0, None),
        ]
    );
}

#[test]
fn what_gdstk_wrote_otherwise_is_refused() {
    let refused = |elements: Vec<Element>| {
        as_gdstk_wrote(library(vec![structure("t", elements)]), "t.gds").map(|_| ())
    };
    let path = element(ElementKind::Path(gds::Path {
        layer: 254,
        datatype: 0,
        path_type: None,
        width: Some(500),
        begin_extension: None,
        end_extension: None,
        points: vec![Point { x: 0, y: 0 }, Point { x: 10, y: 0 }],
    }));
    assert_eq!(
        refused(vec![square(1, 0, 0, 0, 1, 1), path]),
        Err(FillError(
            "t holds a path, which the fill doesn't read".to_string()
        ))
    );
    let array = |origin: (i32, i32), columns_end: (i32, i32), rows_end: (i32, i32), angle| {
        let mut arrayed = placed("c", origin.0, origin.1, None);
        if let ElementKind::Reference(r) = &mut arrayed.kind {
            r.transform = (angle != 0.0).then(|| gds::Transform {
                flags: 0,
                magnification: None,
                angle: Some(gds::Real::from_f64(angle).unwrap()),
            });
            r.array = Some(gds::Array {
                columns: 2,
                rows: 2,
                columns_end: Point {
                    x: columns_end.0,
                    y: columns_end.1,
                },
                rows_end: Point {
                    x: rows_end.0,
                    y: rows_end.1,
                },
            });
        }
        arrayed
    };
    // Along the axes, and turned with them: written as the file has them.
    assert!(refused(vec![array((0, 0), (20, 0), (0, 20), 0.0)]).is_ok());
    assert!(refused(vec![array((5, 5), (25, 5), (5, 25), 90.0)]).is_ok());
    // A column end of y 0 and a row end of x 0 off the origin, which gdstk
    // read along the axes; and vectors along neither axis, whose placements
    // gdstk wrote each a reference.
    for otherwise in [
        array((5, 5), (25, 0), (0, 25), 0.0),
        array((0, 0), (20, 20), (-20, 20), 0.0),
    ] {
        assert_eq!(
            refused(vec![otherwise]),
            Err(FillError(
                "t places c in an array of 2 by 2, which gdstk wrote otherwise, and the fill \
                 doesn't"
                    .to_string()
            ))
        );
    }
    let polygon = |count: i32| {
        element(ElementKind::Boundary(Boundary {
            layer: 1,
            datatype: 0,
            points: (0..count).map(|k| Point { x: k, y: k % 2 }).collect(),
        }))
    };
    for (count, vertices) in [(2, 2), (200, 200)] {
        assert_eq!(
            refused(vec![polygon(count)]),
            Err(FillError(format!(
                "t holds a polygon on 1/0 of {vertices} vertices, where gdstk writes one of 3 to \
                 199"
            )))
        );
    }
    assert!(refused(vec![polygon(199)]).is_ok());
}

#[test]
fn a_generated_polygon_that_gdstk_cut_is_refused() {
    let drawn = library(vec![structure("t", vec![square(34, 0, 0, 0, 3000, 2000)])]);
    let many: Vec<(i32, i32)> = (0..198)
        .map(|k| (500 + k, 500))
        .chain([(697, 700), (500, 700)])
        .collect();
    let generated = library(vec![structure(
        "ledare_fill_run",
        vec![element(ElementKind::Boundary(Boundary {
            layer: 34,
            datatype: 4,
            points: many
                .iter()
                .chain(many.first())
                .map(|&(x, y)| Point { x, y })
                .collect(),
        }))],
    )]);
    assert_eq!(
        filled_by("cut", &drawn.write().unwrap(), &generated, None, 100),
        Err(Failure::Fill(FillError(
            "a polygon on 34/4 of 200 vertices, more than the 199 that gdstk writes as one, \
             which the fill doesn't cut"
                .to_string()
        )))
    );
}

#[test]
fn a_cell_that_places_itself_is_refused() {
    let looped = library(vec![
        structure(
            "t",
            vec![square(1, 0, 0, 0, 1, 1), placed("loop", 0, 0, None)],
        ),
        structure("loop", vec![placed("loop", 0, 0, None)]),
    ]);
    let refusal = FillError("t.gds has a cell that places itself: loop".to_string());
    assert_eq!(
        bottom_up(&looped, "t", &BTreeSet::from(["loop"]), "t.gds"),
        Err(refusal.clone())
    );
    assert_eq!(
        bounding_box(&looped, "t"),
        Err(FillError(
            "t has a cell that places itself: loop".to_string()
        ))
    );
    assert!(flat(&looped, "t", None).is_err());
    assert_eq!(
        filled_by("loop", &looped.write().unwrap(), &nothing(), None, 100),
        Err(Failure::Fill(refusal))
    );
}

#[test]
fn an_edge_past_64_bits_is_refused() {
    let drawn = library(vec![structure(
        "t",
        vec![square(1, 0, 1000, 1000, 16_000, 16_000)],
    )]);
    assert_eq!(
        filled_by("edge", &drawn.write().unwrap(), &nothing(), None, i64::MAX),
        Err(Failure::Fill(FillError(
            "gf180mcuD's fill layer m1 has an edge of 9223372036854775807 nm, which takes t's \
             box past 64 bits"
                .to_string()
        )))
    );
}

#[test]
fn a_generator_that_cant_be_started_is_what_python_raised() {
    let drawn = library(vec![structure("t", vec![square(1, 0, 0, 0, 10, 10)])]);
    let missing = directory("unstarted").join("klayout");
    assert_eq!(
        filled_by(
            "unstarted",
            &drawn.write().unwrap(),
            &nothing(),
            Some(missing.clone()),
            100
        ),
        Err(Failure::Raised(eda::Raised {
            class: "FileNotFoundError",
            words: format!(
                "{}: No such file or directory (os error 2)",
                missing.display()
            ),
        }))
    );
}

#[test]
fn a_mirrored_fills_edge_past_64_bits_is_refused() {
    let at = directory("mirrored_edge");
    let drawn = library(vec![structure(
        "t",
        vec![square(1, 0, -16_000, 1000, 16_000, 16_000)],
    )]);
    let mut fill_spec = spec(vec![]);
    fill_spec.layers[0].edge_nm = i64::MAX;
    let pdk = Pdk {
        name: "gf180mcuD".to_string(),
        verification: pdk_rust_proto::ledare::Verification {
            fill: fill_spec.into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let planned = BTreeMap::from([(
        "t".to_string(),
        Plan {
            mirrored: true,
            ..Plan::default()
        },
    )]);
    let tools = Tools {
        klayout: PathBuf::from("/no/klayout"),
        magic: PathBuf::from("/no/magic"),
    };
    let places = Places {
        workdir: at.join("work"),
        pdk_root: at.clone(),
        runfiles: Vec::new(),
    };
    assert_eq!(
        fill(
            &drawn.write().unwrap(),
            "t.gds",
            &pdk,
            &klayout_config(),
            &tools,
            &planned,
            &places
        ),
        Err(Failure::Fill(FillError(
            "gf180mcuD's fill layer m1 has an edge of 9223372036854775807 nm, which takes t's \
             box past 64 bits"
                .to_string()
        )))
    );
}

#[test]
fn a_turn_that_ledare_doesnt_write_is_refused_whatever_it_places() {
    // The review's: a turn of -90 degrees, of a cell that holds nothing, or
    // that the GDS doesn't hold, which the fill skipped before reading it.
    let turned = gds::Transform {
        flags: 0,
        magnification: None,
        angle: Some(gds::Real::from_f64(-90.0).unwrap()),
    };
    let refused = "A places a cell magnified 1 and turned -90 degrees, which the fill doesn't \
                   read: it reads a magnification of 1 and a turn of 0, 90, 180 or 270 degrees, \
                   as Ledare writes them";
    for elements in [vec![], vec![square(1, 0, 0, 0, 2, 1)]] {
        let library = library(vec![
            structure(
                "A",
                vec![square(1, 0, 0, 0, 5, 5), placed("C", 0, 0, Some(turned))],
            ),
            structure("C", elements),
        ]);
        assert_eq!(
            bounding_box(&library, "A"),
            Err(FillError(refused.to_string()))
        );
        assert_eq!(
            flat(&library, "A", None),
            Err(FillError(refused.to_string()))
        );
    }
    let library = library(vec![structure(
        "A",
        vec![
            square(1, 0, 0, 0, 5, 5),
            placed("absent", 0, 0, Some(turned)),
        ],
    )]);
    assert_eq!(
        bounding_box(&library, "A"),
        Err(FillError(refused.to_string()))
    );
    assert_eq!(
        flat(&library, "A", None),
        Err(FillError(refused.to_string()))
    );
}

#[test]
fn a_transform_is_written_back_as_gdstk_wrote_it() {
    let real = |value: f64| gds::Real::from_f64(value).unwrap();
    let negative_zero = gds::Real::from_bytes([0x80, 0, 0, 0, 0, 0, 0, 0]);
    let held = |flags: u16, magnification: Option<gds::Real>, angle: Option<gds::Real>| {
        held_transform(&gds::Transform {
            flags,
            magnification,
            angle,
        })
    };
    // The review's: an explicit angle of -0, which gdstk compared as a float
    // to 0 and wrote no STRANS of; nor of an angle of 0, a magnification of
    // 1 or absolute bits alone.
    assert_eq!(held(0, None, Some(negative_zero)), None);
    assert_eq!(held(0, Some(real(1.0)), Some(real(0.0))), None);
    assert_eq!(held(gds::Transform::ABSOLUTE_ANGLE, None, None), None);
    // A reflection: its bit alone, no angle of -0 nor a magnification of 1.
    assert_eq!(
        held(
            gds::Transform::REFLECTED | gds::Transform::ABSOLUTE_MAGNIFICATION,
            Some(real(1.0)),
            Some(negative_zero)
        ),
        Some(gds::Transform {
            flags: gds::Transform::REFLECTED,
            magnification: None,
            angle: None,
        })
    );
    // A turn and a magnification, each a real as gdstk encodes one.
    assert_eq!(
        held(0, Some(real(2.5)), Some(real(90.0))),
        Some(gds::Transform {
            flags: 0,
            magnification: Some(real(2.5)),
            angle: Some(real(90.0)),
        })
    );
    for value in [90.0, 180.0, 270.0, 2.5, 1e-3, 1e-9, -0.25] {
        assert_eq!(gdstk_real_of(value), real(value), "{value}");
        assert_eq!(gdstk_real(gdstk_real_of(value)), value);
    }
    assert_eq!(gdstk_real_of(-0.0), gds::Real::from_bytes([0; 8]));
    // Fill retains its historical exponent handling on either side of the
    // seven-bit range.
    assert_eq!(gdstk_real_of(2f64.powi(252)).bytes()[0], 0x80);
    assert_eq!(gdstk_real_of(2f64.powi(-264)).bytes()[0], 0);
    // In a whole GDS, a placement turned -0 degrees is written without one.
    let drawn = library(vec![
        structure(
            "A",
            vec![placed(
                "C",
                0,
                0,
                Some(gds::Transform {
                    flags: 0,
                    magnification: None,
                    angle: Some(negative_zero),
                }),
            )],
        ),
        structure("C", vec![square(1, 0, 0, 0, 2, 1)]),
    ]);
    let wrote = as_gdstk_wrote(drawn, "drawn.gds").unwrap();
    let ElementKind::Reference(reference) = &wrote.structures[0].elements[0].kind else {
        panic!("a reference");
    };
    assert_eq!(reference.transform, None);
}

/// A fake KLayout that writes, as each run's output, the library
/// `runs/<run>.gds` in `at`, `<run>` the name of the run's working
/// directory, or an empty runner where there is none; the libraries
/// `outputs`, by their runs.
fn fake_klayout_by_run(at: &Path, outputs: &[(&str, Library)]) -> PathBuf {
    let runs = at.join("runs");
    std::fs::create_dir_all(&runs).unwrap();
    std::fs::write(runs.join("none.gds"), nothing().write().unwrap()).unwrap();
    for (run, library) in outputs {
        std::fs::write(runs.join(format!("{run}.gds")), library.write().unwrap()).unwrap();
    }
    let tool = at.join("klayout");
    std::fs::write(
        &tool,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in output=*) out=\"${{a#output=}}\"; \
             dir=\"${{out%/*}}\"; run=\"${{dir##*/}}\"; if [ -f {runs}/$run.gds ]; then cp \
             {runs}/$run.gds \"$out\"; else cp {runs}/none.gds \"$out\"; fi;; esac; done\n",
            runs = runs.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    tool
}

/// A placement of `structure` that names its instance `name`.
fn named(
    structure: &str,
    name: &str,
    x: i32,
    y: i32,
    transform: Option<gds::Transform>,
) -> Element {
    let mut found = placed(structure, x, y, transform);
    found.properties = vec![gds::Property {
        attribute: 61,
        value: name.to_string(),
    }];
    found
}

/// A PDK of the tests' fill whose blocks route on m1, drawn on 34/0: its m1
/// fill, 34/4, which the extraction reads as m1, and a diffusion fill,
/// 22/4, which it doesn't; its marks a kept one of m1 and a stripped one.
fn pruning_pdk() -> Pdk {
    let mut fill_spec = spec(vec![
        mark("Metal1_BLK", 34, &["m1"], false),
        mark("COMP_BLK", 22, &[], true),
    ]);
    fill_spec.layers[0].extracted_as = "m1".to_string();
    fill_spec.layers.insert(
        0,
        FillLayer {
            gds: GdsLayer {
                layer: 22,
                datatype: 4,
                ..Default::default()
            }
            .into(),
            layer: "diff".to_string(),
            block: GdsLayer {
                layer: 22,
                datatype: 6,
                ..Default::default()
            }
            .into(),
            edge_nm: 100,
            ..Default::default()
        },
    );
    Pdk {
        name: "gf180mcuD".to_string(),
        verification: pdk_rust_proto::ledare::Verification {
            fill: fill_spec.into(),
            ..Default::default()
        }
        .into(),
        layout: LayoutRules {
            metals: vec!["m1".to_string()],
            layers: vec![Layer {
                name: "m1".to_string(),
                gds: GdsLayer {
                    layer: 34,
                    datatype: 0,
                    ..Default::default()
                }
                .into(),
                ..Default::default()
            }],
            ..Default::default()
        }
        .into(),
        ..Default::default()
    }
}

/// `drawn` filled on `pruning_pdk` by `fake_klayout_by_run` of `outputs`,
/// every structure a block, in a new directory `name`.
fn pruned_by(name: &str, drawn: &Library, outputs: &[(&str, Library)]) -> Result<Filled, Failure> {
    pruned_mirroring(name, drawn, outputs, &[])
}

/// `drawn` filled as `pruned_by` fills it, the blocks `mirrored` mirrored.
fn pruned_mirroring(
    name: &str,
    drawn: &Library,
    outputs: &[(&str, Library)],
    mirrored: &[&str],
) -> Result<Filled, Failure> {
    let at = directory(name);
    let tool = fake_klayout_by_run(&at, outputs);
    let planned: BTreeMap<String, Plan> = (drawn.structures.iter())
        .map(|s| {
            let plan = Plan {
                mirrored: mirrored.contains(&s.name.as_str()),
                ..Plan::default()
            };
            (s.name.clone(), plan)
        })
        .collect();
    let places = Places {
        workdir: at.join("work"),
        pdk_root: at.clone(),
        runfiles: Vec::new(),
    };
    let tools = Tools {
        klayout: tool,
        magic: PathBuf::from("/no/magic"),
    };
    let top = drawn.tops()[0].name.clone();
    fill(
        &drawn.write().unwrap(),
        &format!("{top}.gds"),
        &pruning_pdk(),
        &klayout_config(),
        &tools,
        &planned,
        &places,
    )
}

/// What a generator writes of a run: its runner, holding `squares`.
pub(super) fn generated(squares: &[(u16, u16, i32, i32, i32, i32)]) -> Library {
    library(vec![structure(
        "ledare_fill_run",
        (squares.iter())
            .map(|&(l, d, x0, y0, x1, y1)| square(l, d, x0, y0, x1, y1))
            .collect(),
    )])
}

/// The block c, 10 by 10 um, which draws no metal; and its squares: A and B
/// of m1, D of diffusion, and E of m1, which its own fill hasn't.
fn block_c() -> Structure {
    structure("c", vec![square(1, 0, 0, 0, 10_000, 10_000)])
}
const A: (u16, u16, i32, i32, i32, i32) = (34, 4, 500, 4000, 1500, 5000);
const B: (u16, u16, i32, i32, i32, i32) = (34, 4, 6000, 6000, 7000, 7000);
const D: (u16, u16, i32, i32, i32, i32) = (22, 4, 7000, 1000, 8000, 2000);
const E: (u16, u16, i32, i32, i32, i32) = (34, 4, 8000, 8000, 9000, 9000);

/// A quarter turn, as Ledare writes one.
fn quarter() -> gds::Transform {
    gds::Transform {
        flags: 0,
        magnification: None,
        angle: Some(gds::Real::from_f64(90.0).unwrap()),
    }
}

/// The structure `name` of `library`.
fn written<'l>(library: &'l Library, name: &str) -> &'l Structure {
    (library.structures.iter())
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
}

/// The references of a structure: what each places, where, and how turned.
fn placed_by(structure: &Structure) -> Vec<(String, (i32, i32), Option<gds::Transform>)> {
    (structure.elements.iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Reference(r) => {
                Some((r.structure.clone(), (r.origin.x, r.origin.y), r.transform))
            }
            _ => None,
        })
        .collect()
}

/// The squares and marks of a structure: each its layer, its datatype and
/// its lower-left and upper-right corners.
fn shapes_of(structure: &Structure) -> Vec<(u16, u16, i32, i32, i32, i32)> {
    (structure.elements.iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Boundary(b) => Some((
                b.layer,
                b.datatype,
                b.points[0].x,
                b.points[0].y,
                b.points[2].x,
                b.points[2].y,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_placement_under_its_placers_metal_takes_a_pruned_fill_of_its_own() {
    // t places c three times: under an m1 wire at X1, under nothing at X2,
    // and turned a quarter under a wire at X3 that stands where X1's does
    // in c's frame. The generator, with the wire in view, leaves out A and
    // adds E, which isn't c's: X1 and X3 take c's fill less A, in one cell,
    // and X2 c's whole fill.
    let drawn = library(vec![
        structure(
            "t",
            vec![
                square(34, 0, 2000, -1000, 3000, 11_000),
                square(34, 0, 30_000, 2000, 41_000, 3000),
                named("c", "X1", 0, 0, None),
                named("c", "X2", 20_000, 0, None),
                named("c", "X3", 40_000, 0, Some(quarter())),
            ],
        ),
        block_c(),
    ]);
    let filled = pruned_by(
        "pruned",
        &drawn,
        &[("0", generated(&[A, B, D])), ("0-0", generated(&[B, D, E]))],
    )
    .expect("filled");
    let library = gds::read(&filled.gds).unwrap();
    let cut = pruned::pruned_name(
        "c",
        &[D, B]
            .iter()
            .map(|&(l, d, x0, y0, x1, y1)| {
                let (x0, y0, x1, y1) = (i64::from(x0), i64::from(y0), i64::from(x1), i64::from(y1));
                (l, d, vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
            })
            .collect(),
    );
    let names: Vec<&str> = library.structures.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["t", "c", "c_fill", cut.as_str(), "t_fill"]);
    assert_eq!(
        library
            .tops()
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["t"]
    );
    // No drawn cell but the top's places a fill cell; the top's fill places
    // each placement's where the top places it.
    assert!(placed_by(written(&library, "c")).is_empty());
    assert_eq!(
        placed_by(written(&library, "t"))
            .last()
            .map(|p| p.0.as_str()),
        Some("t_fill")
    );
    let turned = pruned::reference(
        &cut,
        (
            Turn {
                reflected: false,
                quarters: 1,
            },
            (40_000, 0),
        ),
    )
    .unwrap();
    let ElementKind::Reference(turned) = turned.kind else {
        panic!("a reference");
    };
    assert_eq!(
        placed_by(written(&library, "t_fill")),
        [
            (cut.clone(), (0, 0), None),
            ("c_fill".to_string(), (20_000, 0), None),
            (cut.clone(), (40_000, 0), turned.transform),
        ]
    );
    // The fill cells: their squares, then the kept mark, the stripped one
    // taken off; the top's both marks over its box.
    let metal1 = (34, 5, 0, 0, 10_000, 10_000);
    assert_eq!(shapes_of(written(&library, "c_fill")), [D, A, B, metal1]);
    assert_eq!(shapes_of(written(&library, &cut)), [D, B, metal1]);
    let top_box = (0, -1000, 41_000, 11_000);
    assert_eq!(
        shapes_of(written(&library, "t_fill")),
        [
            (34, 5, top_box.0, top_box.1, top_box.2, top_box.3),
            (22, 5, top_box.0, top_box.1, top_box.2, top_box.3)
        ]
    );
    let lost = |count: u64| LayerCount {
        layer: "m1".to_string(),
        polygons: count,
        ..Default::default()
    };
    let placement = |name: &str, fill_cell: &str, removed: Vec<LayerCount>| PlacedFill {
        path: vec![step(name, None)],
        cell: "c".to_string(),
        fill_cell: fill_cell.to_string(),
        removed,
        ..Default::default()
    };
    assert_eq!(
        filled.removed.placements,
        [
            placement("X1", &cut, vec![lost(1)]),
            placement("X2", "c_fill", vec![]),
            placement("X3", &cut, vec![lost(1)]),
        ]
    );
    // The generator ran once with the wire in view, beside c, clipped to its
    // box, in its frame.
    let at = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("pruned/work");
    let input = gds::read(&std::fs::read(at.join("0-0/cell.gds")).unwrap()).unwrap();
    assert!(
        shapes_of(written(&input, "ledare_fill_run")).contains(&(34, 0, 2000, 0, 3000, 10_000))
    );
    assert!(!at.join("0-1").exists());
}

#[test]
fn a_square_that_one_level_leaves_out_doesnt_return_at_the_next() {
    // t places m, which places c under an m1 wire; t draws another wire
    // over c. With m's wire in view, the generator leaves out A; with both,
    // it leaves out B and gives A again. c's fill in t is c's own less both.
    let drawn = library(vec![
        structure(
            "t",
            vec![
                square(34, 0, 5000, -1000, 5500, 11_000),
                named("m", "M", 0, 0, None),
            ],
        ),
        structure(
            "m",
            vec![
                square(34, 0, 2000, -1000, 3000, 11_000),
                named("c", "C", 0, 0, None),
            ],
        ),
        block_c(),
    ]);
    let filled = pruned_by(
        "nested",
        &drawn,
        &[
            ("0", generated(&[A, B, D])),
            ("0-0", generated(&[A, D])),
            ("0-1", generated(&[B, D])),
        ],
    )
    .expect("filled");
    let library = gds::read(&filled.gds).unwrap();
    let kept: Vec<&PlacedFill> = (filled.removed.placements.iter())
        .filter(|p| p.cell == "c")
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].path, [step("M", None), step("C", None)]);
    assert_eq!(kept[0].removed[0].polygons, 2);
    assert_eq!(shapes_of(written(&library, &kept[0].fill_cell))[..1], [D]);
    assert_eq!(shapes_of(written(&library, &kept[0].fill_cell)).len(), 2);
    // m's own layout: c's fill less A alone, which holds every square of
    // c's that t's does.
    let alone = library_of_m(&drawn);
    let mine = pruned_by(
        "nested_middle",
        &alone,
        &[("0", generated(&[A, B, D])), ("0-0", generated(&[B, D]))],
    )
    .expect("filled");
    let middle = gds::read(&mine.gds).unwrap();
    let fill_cell = &mine.removed.placements[0].fill_cell;
    let middles: BTreeSet<_> = shapes_of(written(&middle, fill_cell)).into_iter().collect();
    let tops: BTreeSet<_> = shapes_of(written(&library, &kept[0].fill_cell))
        .into_iter()
        .collect();
    assert!(tops.is_subset(&middles), "{tops:?} of {middles:?}");
    assert!(middles.contains(&B) && !tops.contains(&B));
}

/// The library of `drawn`'s m and what it places, m its top.
fn library_of_m(drawn: &Library) -> Library {
    library(
        (drawn.structures.iter())
            .filter(|s| s.name != "t")
            .cloned()
            .collect(),
    )
}

#[test]
fn a_cell_whose_every_placement_is_pruned_is_written_pruned_alone() {
    let drawn = library(vec![
        structure(
            "t",
            vec![
                square(34, 0, 2000, -1000, 3000, 11_000),
                square(34, 0, 22_000, -1000, 23_000, 11_000),
                named("c", "X1", 0, 0, None),
                named("c", "X2", 20_000, 0, None),
            ],
        ),
        block_c(),
    ]);
    let filled = pruned_by(
        "every",
        &drawn,
        &[("0", generated(&[A, B, D])), ("0-0", generated(&[B, D]))],
    )
    .expect("filled");
    let library = gds::read(&filled.gds).unwrap();
    let names: Vec<&str> = library.structures.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(!names.contains(&"c_fill"));
    assert!(names[2].starts_with("c_pruned_") && names[2].ends_with(SUFFIX));
    assert_eq!(
        library
            .tops()
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["t"]
    );
}

#[test]
fn a_pruning_that_changes_fill_that_is_kept_whole_is_refused() {
    let drawn = library(vec![
        structure(
            "t",
            vec![
                square(34, 0, 2000, -1000, 3000, 11_000),
                named("c", "X1", 0, 0, None),
            ],
        ),
        block_c(),
    ]);
    let moved = (22, 4, 7000, 3000, 8000, 4000);
    assert_eq!(
        pruned_by(
            "whole",
            &drawn,
            &[
                ("0", generated(&[A, B, D])),
                ("0-0", generated(&[B, moved]))
            ],
        ),
        Err(Failure::Fill(FillError(
            "c's diff fill, which the extraction doesn't read as a conductor and which the fill \
             keeps whole, is other where the metal that its placers draw over it at X1 stands in \
             view: the generator leaves out 1 of its squares there and adds 1, and the fill \
             takes no part of such fill"
                .to_string()
        )))
    );
}

/// A step of a placement's path, as what the fill removed names it: its
/// name, and of a placement of an array its column and row.
fn step(name: &str, member: Option<(u32, u32)>) -> PathStep {
    PathStep {
        name: name.to_string(),
        member: member
            .map(|(column, row)| ArrayMember {
                column,
                row,
                ..Default::default()
            })
            .into(),
        ..Default::default()
    }
}

#[test]
fn each_member_of_an_array_is_its_own_placement() {
    // t places c as a named array of two columns, XBANK, and draws an m1
    // wire over the second alone: the second takes a pruned fill and the
    // first the whole, each named by its column and row.
    let mut bank = named("c", "XBANK", 0, 0, None);
    if let ElementKind::Reference(r) = &mut bank.kind {
        r.array = Some(gds::Array {
            columns: 2,
            rows: 1,
            columns_end: Point { x: 40_000, y: 0 },
            rows_end: Point { x: 0, y: 20_000 },
        });
    }
    let drawn = library(vec![
        structure(
            "t",
            vec![square(34, 0, 22_000, -1000, 23_000, 11_000), bank],
        ),
        block_c(),
    ]);
    let filled = pruned_by(
        "array",
        &drawn,
        &[("0", generated(&[A, B, D])), ("0-0", generated(&[B, D]))],
    )
    .expect("filled");
    let placements: Vec<(Vec<PathStep>, bool)> = (filled.removed.placements.iter())
        .map(|p| (p.path.clone(), p.fill_cell == "c_fill"))
        .collect();
    assert_eq!(
        placements,
        [
            (vec![step("XBANK", Some((0, 0)))], true),
            (vec![step("XBANK", Some((1, 0)))], false),
        ]
    );
    let library = gds::read(&filled.gds).unwrap();
    let pruned = &filled.removed.placements[1].fill_cell;
    assert_eq!(
        placed_by(written(&library, "t_fill")),
        [
            ("c_fill".to_string(), (0, 0), None),
            (pruned.clone(), (20_000, 0), None),
        ]
    );
}

/// A boundary on m1, 34/0, of `points`.
fn on_m1(points: &[(i32, i32)]) -> Element {
    let mut closed: Vec<Point> = points.iter().map(|&(x, y)| Point { x, y }).collect();
    closed.push(closed[0]);
    element(ElementKind::Boundary(Boundary {
        layer: 34,
        datatype: 0,
        points: closed,
    }))
}

/// A boundary of 199 vertices, all on a circle of 4 um about (5, 5) um
/// moved `dx` nm but one, at (10.01, 5) um moved so.
fn spiked(dx: i32) -> Vec<(i32, i32)> {
    let mut points: Vec<(i32, i32)> = (0..199)
        .map(|k| {
            let angle = 2.0 * std::f64::consts::PI * f64::from(k) / 199.0;
            (
                (5000.0 + 4000.0 * angle.cos()).round() as i32 + dx,
                (5000.0 + 4000.0 * angle.sin()).round() as i32,
            )
        })
        .collect();
    points[0] = (10_010 + dx, 5000);
    points
}

/// The rectangles on m1 of the runner that the generator read in the run
/// `run` of the fill in the directory `name`.
fn m1_given(name: &str, run: &str) -> Vec<(i32, i32, i32, i32)> {
    let at = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name)
        .join("work")
        .join(run);
    let input = gds::read(&std::fs::read(at.join("cell.gds")).unwrap()).unwrap();
    (written(&input, "ledare_fill_run").elements.iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Boundary(b) if (b.layer, b.datatype) == (34, 0) => {
                assert_eq!(b.points.len(), 5, "a rectangle");
                Some((b.points[0].x, b.points[0].y, b.points[2].x, b.points[2].y))
            }
            _ => None,
        })
        .collect()
}

/// Whether a rectangle of `given` holds `(x, y)` inside it.
fn holds(given: &[(i32, i32, i32, i32)], (x, y): (i32, i32)) -> bool {
    (given.iter()).any(|&(x0, y0, x1, y1)| x0 < x && x < x1 && y0 < y && y < y1)
}

#[test]
fn a_parents_shape_with_an_edge_aslant_is_given_as_its_box_within_the_blocks() {
    // The review's boundary of 199 vertices over c, one beyond its right
    // side: not clipped polygon by polygon, which took it past the 199
    // vertices that a boundary holds, but given as its box within c's, one
    // rectangle, which covers more than it.
    let points = spiked(0);
    let drawn = library(vec![
        structure("t", vec![on_m1(&points), named("c", "X1", 0, 0, None)]),
        block_c(),
    ]);
    let filled = pruned_by(
        "many",
        &drawn,
        &[("0", generated(&[A, B, D])), ("0-0", generated(&[B, D]))],
    )
    .expect("filled, not refused");
    assert_eq!(
        filled.removed.placements[0].removed[0].polygons, 1,
        "the shape in view"
    );
    let xs = points.iter().map(|p| p.0);
    let ys = points.iter().map(|p| p.1);
    let around = (
        xs.clone().min().unwrap(),
        ys.clone().min().unwrap(),
        xs.max().unwrap().min(10_000),
        ys.max().unwrap(),
    );
    assert_eq!(m1_given("many", "0-0"), [around]);
}

#[test]
fn a_mirrored_blocks_placer_shape_is_imaged_by_its_region_not_its_pieces() {
    // The review's specimen: the boundary of 199 vertices and c's box moved
    // 5.5 um left, c mirrored, its axis through both. The shape reaches right
    // of the axis, so its image stands beside the part that the generator
    // fills, near (0.5, 8.99) um as near (-0.5, 8.99).
    let points = spiked(-5500);
    let drawn = library(vec![
        structure("t", vec![on_m1(&points), named("c", "X1", 0, 0, None)]),
        structure("c", vec![square(1, 0, -5500, 0, 4500, 10_000)]),
    ]);
    pruned_mirroring("moved", &drawn, &[], &["c"]).expect("filled");
    let band = m1_given("moved", "0-0/band");
    for point in [(500, 8990), (-500, 8990)] {
        assert!(holds(&band, point), "{point:?}: {band:?}");
    }
    // A part of a metal's region that reaches right of the axis is imaged
    // as a whole, its rectangles that keep left of it too: an arm left of
    // the axis, which touches a bar across it along an edge, stands imaged
    // right of the axis, where nothing else is.
    let drawn = library(vec![
        structure(
            "t",
            vec![
                square(34, 0, -500, 1000, 1000, 9000),
                square(34, 0, -3000, 8500, -500, 9500),
                named("c", "X1", 0, 0, None),
            ],
        ),
        structure("c", vec![square(1, 0, -5000, 0, 5000, 10_000)]),
    ]);
    pruned_mirroring("arm", &drawn, &[], &["c"]).expect("filled");
    let band = m1_given("arm", "0-0/band");
    assert!(holds(&band, (2000, 9250)), "{band:?}");
    assert!(holds(&band, (-2000, 9250)), "{band:?}");
    assert!(!holds(&band, (4000, 9250)), "{band:?}");
}

/// The box of the runner that the generator read in the run `run` of the
/// fill in the directory `name`.
pub(super) fn runner_box(name: &str, run: &str) -> Option<BoxNm> {
    let at = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name)
        .join("work")
        .join(run);
    let input = gds::read(&std::fs::read(at.join("cell.gds")).unwrap()).unwrap();
    bounding_box(&input, "ledare_fill_run").unwrap()
}

#[test]
fn a_pruning_run_fills_the_frame_of_the_blocks_own_run() {
    // The review's specimen, at a tenth: c mirrored, 40 um left of its axis
    // and 10 right, drawn at its corners, under a parent's m1 arm left of
    // the axis that a bar across the axis joins. The part is imaged whole,
    // the arm's image reaching 30 um right of the axis, past c's own shapes
    // and their images; each run of the pruning reads the frame of c's own
    // run, the arm's image in view within it.
    let corners: Vec<Element> = [(-40_000, 0), (-40_000, 9000), (9000, 0), (9000, 9000)]
        .into_iter()
        .map(|(x, y)| square(1, 0, x, y, x + 1000, y + 1000))
        .collect();
    let drawn = library(vec![
        structure(
            "t",
            vec![
                square(34, 0, -30_000, 5000, -50, 5200),
                square(34, 0, -50, 5000, 100, 5200),
                named("c", "X1", 0, 0, None),
            ],
        ),
        structure("c", corners),
    ]);
    pruned_mirroring("framed", &drawn, &[], &["c"]).expect("filled");
    for run in ["band", "beyond"] {
        let own = runner_box("framed", &format!("0/{run}"));
        assert!(own.is_some(), "{run}");
        assert_eq!(runner_box("framed", &format!("0-0/{run}")), own, "{run}");
    }
    let band = m1_given("framed", "0-0/band");
    assert!(holds(&band, (20_000, 5100)), "the arm's image: {band:?}");
}

#[test]
fn count_mirrored_distinguishes_generator_failures_from_setup_and_io_faults() {
    use pdk_rust_proto::ledare::FillBoundary;

    let at = directory("count_errors");
    let drawn = library(vec![structure(
        "t",
        vec![square(34, 0, -5000, 0, 5000, 10_000)],
    )]);
    let drawn_bytes = drawn.write().unwrap();
    let filled_lib = library(vec![
        structure("t", vec![square(34, 0, -5000, 0, 5000, 10_000)]),
        structure(
            "t_fill",
            vec![
                square(34, 4, 200, 200, 400, 400),
                square(34, 4, -400, 200, -200, 400),
            ],
        ),
    ]);
    let filled_bytes = filled_lib.write().unwrap();
    let planned = BTreeMap::from([(
        "t".to_string(),
        Plan {
            mirrored: true,
            across_middle: true,
            ..Plan::default()
        },
    )]);
    let klayout_pdk = Pdk {
        name: "gf180mcuD".to_string(),
        verification: pdk_rust_proto::ledare::Verification {
            fill: spec(vec![]).into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let write_stub = |name: &str, body: &str| -> PathBuf {
        let path = at.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };

    // 1) Unreadable Magic tech file stays fatal.
    let magic_pdk = Pdk {
        name: "sky130A".to_string(),
        verification: pdk_rust_proto::ledare::Verification {
            fill: Fill {
                layers: spec(vec![]).layers,
                ..Default::default()
            }
            .into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let magic_config = FillConfig {
        generator: Some(generator::Generator::Magic(Box::new(MagicFill {
            tech: "missing.tech".to_string(),
            style: "gdsfill".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let cfg = klayout_config();
    let noop = write_stub("noop.sh", "#!/bin/sh\nexit 0\n");
    let magic_err = count_mirrored(
        &drawn_bytes,
        &filled_bytes,
        "drawn.gds",
        "filled.gds",
        &magic_pdk,
        &magic_config,
        &Tools {
            klayout: noop.clone(),
            magic: noop.clone(),
        },
        &planned,
        &Places {
            workdir: at.join("work_magic_tech"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    )
    .expect_err("unreadable Magic tech file must stay fatal");
    assert!(
        magic_err.to_string().contains("missing.tech"),
        "unexpected error: {magic_err}"
    );

    // 2) Missing tool binary stays fatal.
    let missing_err = count_mirrored(
        &drawn_bytes,
        &filled_bytes,
        "drawn.gds",
        "filled.gds",
        &klayout_pdk,
        &cfg,
        &Tools {
            klayout: at.join("no_such_klayout"),
            magic: noop.clone(),
        },
        &planned,
        &Places {
            workdir: at.join("work_missing_tool"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    )
    .expect_err("missing KLayout binary must stay fatal");
    assert!(
        missing_err.to_string().contains("no_such_klayout"),
        "unexpected error: {missing_err}"
    );

    // 3) KLayout exits non-zero -> deterministic fixed sentence + actual counts.
    let failing = write_stub("fail.sh", "#!/bin/sh\necho boom >&2\nexit 1\n");
    let c1 = count_mirrored(
        &drawn_bytes,
        &filled_bytes,
        "drawn.gds",
        "filled.gds",
        &klayout_pdk,
        &cfg,
        &Tools {
            klayout: failing.clone(),
            magic: noop.clone(),
        },
        &planned,
        &Places {
            workdir: at.join("work_fail_1"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    )
    .expect("exiting-1 generator degrades cleanly");
    let c2 = count_mirrored(
        &drawn_bytes,
        &filled_bytes,
        "drawn.gds",
        "filled.gds",
        &klayout_pdk,
        &cfg,
        &Tools {
            klayout: failing,
            magic: noop.clone(),
        },
        &planned,
        &Places {
            workdir: at.join("work_fail_2"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    )
    .expect("second exiting-1 generator degrades cleanly");
    assert_eq!(
        c1.mirrored.comparison_error,
        "KLayout exited unsuccessfully"
    );
    assert_eq!(c1.mirrored, c2.mirrored);
    assert_eq!(c1.mirrored.layers.len(), 1);
    assert_eq!(c1.mirrored.layers[0].across_middle, 2);
    assert_eq!(c1.mirrored.layers[0].across_axis, 0);
    assert!(c1.diagnostic.is_some());

    // 4) KLayout exits 0 without writing output GDS -> fixed sentence.
    let silent = count_mirrored(
        &drawn_bytes,
        &filled_bytes,
        "drawn.gds",
        "filled.gds",
        &klayout_pdk,
        &cfg,
        &Tools {
            klayout: noop.clone(),
            magic: noop.clone(),
        },
        &planned,
        &Places {
            workdir: at.join("work_silent"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    )
    .expect("generator writing nothing degrades cleanly");
    assert_eq!(
        silent.mirrored.comparison_error,
        "KLayout wrote no output GDS"
    );

    // 5) KLayout writes invalid GDS -> fixed sentence.
    let bad_out = write_stub(
        "bad_out.sh",
        "#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in output=*) printf 'garbage' > \
         \"${a#output=}\";; esac; done\n",
    );
    let invalid = count_mirrored(
        &drawn_bytes,
        &filled_bytes,
        "drawn.gds",
        "filled.gds",
        &klayout_pdk,
        &cfg,
        &Tools {
            klayout: bad_out,
            magic: noop.clone(),
        },
        &planned,
        &Places {
            workdir: at.join("work_invalid"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    )
    .expect("invalid generator output degrades cleanly");
    assert_eq!(
        invalid.mirrored.comparison_error,
        "KLayout wrote an invalid fill GDS"
    );

    // 6) Axis-only mirrored fill refusal -> fixed sentence.
    let mut boundary_spec = spec(vec![]);
    boundary_spec.layers[0].boundaries.push(FillBoundary {
        name: "well".to_string(),
        gds: GdsLayer {
            layer: 64,
            datatype: 20,
            ..Default::default()
        }
        .into(),
        outside_nm: 100,
        inside_nm: 100,
        ..Default::default()
    });
    let boundary_pdk = Pdk {
        name: "gf180mcuD".to_string(),
        verification: pdk_rust_proto::ledare::Verification {
            fill: boundary_spec.into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let refused_drawn = library(vec![structure(
        "t",
        vec![
            square(34, 0, -5000, 0, 5000, 10_000),
            square(64, 20, -2000, 1000, 0, 5000),
            square(64, 20, 0, 1000, 2000, 5000),
        ],
    )])
    .write()
    .unwrap();
    let refused = count_mirrored(
        &refused_drawn,
        &filled_bytes,
        "drawn.gds",
        "filled.gds",
        &boundary_pdk,
        &cfg,
        &Tools {
            klayout: noop.clone(),
            magic: noop.clone(),
        },
        &planned,
        &Places {
            workdir: at.join("work_refused"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    )
    .expect("mirrored fill refusal degrades cleanly");
    assert_eq!(
        refused.mirrored.comparison_error,
        "the mirrored fill refused the layout for the axis-only run"
    );

    // 7) Output behind a directory without search permission stays fatal in
    //    `count_mirrored` (`try_exists` keeps the EACCES error instead of
    //    treating it as absent), while the real fill (`fill::fill`) keeps
    //    `main`'s exact `"wrote nothing"` message.
    let locked = at.join("locked_out");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("out.gds"), b"").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let unreadable = write_stub(
        "unreadable.sh",
        &format!(
            "#!/bin/sh\nln -s '{}' filled.gds\nexit 0\n",
            locked.join("out.gds").display()
        ),
    );
    let real_unreadable_workdir = at.join("work_real_unreadable");
    let real_unreadable_result = fill(
        &drawn_bytes,
        "drawn.gds",
        &klayout_pdk,
        &cfg,
        &Tools {
            klayout: unreadable.clone(),
            magic: noop.clone(),
        },
        &planned,
        &Places {
            workdir: real_unreadable_workdir.clone(),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    );
    let unreadable_result = count_mirrored(
        &drawn_bytes,
        &filled_bytes,
        "drawn.gds",
        "filled.gds",
        &klayout_pdk,
        &cfg,
        &Tools {
            klayout: unreadable,
            magic: noop.clone(),
        },
        &planned,
        &Places {
            workdir: at.join("work_unreadable"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    );
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        real_unreadable_result,
        Err(Failure::Fill(FillError(format!(
            "gf180mcuD's fill of t wrote nothing; see {}",
            real_unreadable_workdir.join("0/band").display()
        ))))
    );
    let unreadable_err =
        unreadable_result.expect_err("unreadable output lookup must remain a fatal error");
    assert!(
        unreadable_err.to_string().contains("filled.gds"),
        "unexpected error: {unreadable_err}"
    );

    // 8) Generator terminated by a signal (SIGTERM) stays fatal.
    let signalled = write_stub("signalled.sh", "#!/bin/sh\nkill -TERM $$\n");
    let sig_err = count_mirrored(
        &drawn_bytes,
        &filled_bytes,
        "drawn.gds",
        "filled.gds",
        &klayout_pdk,
        &cfg,
        &Tools {
            klayout: signalled,
            magic: noop,
        },
        &planned,
        &Places {
            workdir: at.join("work_signalled"),
            pdk_root: at,
            runfiles: Vec::new(),
        },
    )
    .expect_err("signalled generator must remain a fatal error");
    assert!(
        sig_err.to_string().contains("failed; see "),
        "unexpected error: {sig_err}"
    );
}

#[test]
fn fill_config_path_validation_refuses_empty_absolute_and_parent_paths() {
    assert_eq!(
        relative_pdk_path("klayout.script", "gf180mcuD/libs.tech/fill.rb"),
        Ok("gf180mcuD/libs.tech/fill.rb")
    );
    assert_eq!(
        relative_pdk_path("klayout.script", ""),
        Err(FillError("FillConfig.klayout.script is empty".to_string()))
    );
    assert_eq!(
        relative_pdk_path("klayout.script", "/etc/fill.rb"),
        Err(FillError(
            "FillConfig.klayout.script must be relative to PDK_ROOT, not '/etc/fill.rb'"
                .to_string()
        ))
    );
    assert_eq!(
        relative_pdk_path("magic.tech", "../sky130A-GDS.tech"),
        Err(FillError(
            "FillConfig.magic.tech must be relative to PDK_ROOT, not '../sky130A-GDS.tech'"
                .to_string()
        ))
    );
    assert_eq!(
        relative_pdk_path("magic.tech", "sky130A/libs.tech/../../outside/tech"),
        Err(FillError(
            "FillConfig.magic.tech must be relative to PDK_ROOT, not \
             'sky130A/libs.tech/../../outside/tech'"
                .to_string()
        ))
    );
    let root = directory("bad_tech");
    let bad_magic = MagicFill {
        tech: "../outside.tech".to_string(),
        style: "wafflefill()".to_string(),
        ..Default::default()
    };
    assert_eq!(
        magic_tech(&root, &bad_magic, &root),
        Err(FillError(
            "FillConfig.magic.tech must be relative to PDK_ROOT, not '../outside.tech'".to_string()
        ))
    );
}

#[test]
fn fill_runs_the_configured_generator() {
    let at = directory("config_over_descriptor");
    let drawn = library(vec![structure(
        "t",
        vec![square(1, 0, 1000, 1000, 16_000, 16_000)],
    )]);
    let filled_out = library(vec![structure(
        "ledare_fill_run",
        vec![square(34, 4, 2000, 2000, 2500, 2500)],
    )]);
    let filled_path = at.join("fake_filled.gds");
    std::fs::write(&filled_path, filled_out.write().unwrap()).unwrap();
    let tool = fake_klayout(&at, &filled_path);
    // The descriptor holds the fill's policy alone; `fill()` runs the
    // KLayout generator of the tool's configuration, `FillConfig`.
    let pdk = Pdk {
        name: "gf180mcuD".to_string(),
        verification: pdk_rust_proto::ledare::Verification {
            fill: spec(vec![]).into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let planned = BTreeMap::from([("t".to_string(), Plan::default())]);
    let tools = Tools {
        klayout: tool,
        magic: PathBuf::from("/no/magic"),
    };
    let places = Places {
        workdir: at.join("work"),
        pdk_root: at.clone(),
        runfiles: Vec::new(),
    };
    let done = fill(
        &drawn.write().unwrap(),
        "t.gds",
        &pdk,
        &klayout_config(),
        &tools,
        &planned,
        &places,
    )
    .expect("fill runs the generator of its FillConfig");
    let written = gds::read(&done.gds).unwrap();
    assert_eq!(
        written
            .structures
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["t", "t_fill"]
    );
}

/// The strip of the frame `frame`, from `x0` to `x1` nm, as a cell lists it.
fn fill_strip(
    frame: &str,
    x0: i64,
    x1: i64,
    axis_x: Option<i64>,
    twice_axis_y: Option<i64>,
) -> cell_rust_proto::ledare::FillStrip {
    cell_rust_proto::ledare::FillStrip {
        frame: frame.to_string(),
        x0,
        x1,
        axis_x,
        twice_axis_y,
        ..Default::default()
    }
}

/// The strip of the frame `frame` as the fill reads it.
fn read_strip(
    frame: &str,
    x0: i64,
    x1: i64,
    axis_x: Option<i64>,
    twice_axis_y: Option<i64>,
) -> Strip {
    Strip {
        frame: frame.to_string(),
        x0,
        x1,
        axis_x,
        twice_axis_y,
    }
}

/// Three strips across the box of t, from -20 to 20 um and 0 to 10 um
/// (`strips_block`): a's, mirrored left to right about x = -10 um; b's, top to
/// bottom about y = 5 um; and c's, neither way.
pub(super) fn three_strips() -> Vec<Strip> {
    vec![
        read_strip("a", -20_000, 0, Some(-10_000), None),
        read_strip("b", 0, 12_000, None, Some(10_000)),
        read_strip("c", 12_000, 20_000, None, None),
    ]
}

/// The plan of a block whose fill is mirrored strip by strip, `strips`.
pub(super) fn by_strips(strips: Vec<Strip>) -> Plan {
    Plan {
        mirrored: true,
        strips,
        ..Plan::default()
    }
}

/// The block t of the strips' tests, 40 by 10 um about x = 0, which draws no
/// metal.
pub(super) fn strips_block() -> Structure {
    structure("t", vec![square(1, 0, -20_000, 0, 20_000, 10_000)])
}

/// A fake KLayout as `fake_klayout_by_run`, but that tells each run by its
/// working directory's parent's name and its own, joined by `_`: `0_rest` of
/// a block's own run, `0-0_rest` of its pruning run.
pub(super) fn fake_klayout_by_path(at: &Path, outputs: &[(&str, Library)]) -> PathBuf {
    let runs = at.join("runs");
    std::fs::create_dir_all(&runs).unwrap();
    std::fs::write(runs.join("none.gds"), nothing().write().unwrap()).unwrap();
    for (run, library) in outputs {
        std::fs::write(runs.join(format!("{run}.gds")), library.write().unwrap()).unwrap();
    }
    let tool = at.join("klayout");
    std::fs::write(
        &tool,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in output=*) out=\"${{a#output=}}\"; \
             dir=\"${{out%/*}}\"; up=\"${{dir%/*}}\"; run=\"${{up##*/}}_${{dir##*/}}\"; if [ -f \
             {runs}/$run.gds ]; then cp {runs}/$run.gds \"$out\"; else cp {runs}/none.gds \
             \"$out\"; fi;; esac; done\n",
            runs = runs.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    tool
}

/// `drawn` filled on `pruning_pdk` by `fake_klayout_by_path` of `outputs`,
/// each block as `planned` says, in a new directory `name`.
pub(super) fn filled_planned(
    name: &str,
    drawn: &Library,
    outputs: &[(&str, Library)],
    planned: &BTreeMap<String, Plan>,
) -> Result<Filled, Failure> {
    let at = directory(name);
    let tools = Tools {
        klayout: fake_klayout_by_path(&at, outputs),
        magic: PathBuf::from("/no/magic"),
    };
    let places = Places {
        workdir: at.join("work"),
        pdk_root: at.clone(),
        runfiles: Vec::new(),
    };
    let top = drawn.tops()[0].name.clone();
    fill(
        &drawn.write().unwrap(),
        &format!("{top}.gds"),
        &pruning_pdk(),
        &klayout_config(),
        &tools,
        planned,
        &places,
    )
}

/// The rectangles on `on` of the runner that the generator read in the run
/// `run` of the fill in the directory `name`, each its corners.
pub(super) fn given_on(name: &str, run: &str, on: (u16, u16)) -> Vec<BoxNm> {
    let at = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name)
        .join("work")
        .join(run);
    let input = gds::read(&std::fs::read(at.join("cell.gds")).unwrap()).unwrap();
    (written(&input, "ledare_fill_run").elements.iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Boundary(b) if (b.layer, b.datatype) == on => {
                assert_eq!(b.points.len(), 5, "a rectangle");
                let (p, q) = (b.points[0], b.points[2]);
                Some((
                    i64::from(p.x.min(q.x)),
                    i64::from(p.y.min(q.y)),
                    i64::from(p.x.max(q.x)),
                    i64::from(p.y.max(q.y)),
                ))
            }
            _ => None,
        })
        .collect()
}

/// The names of the runs in the working directory `at` of the fill in the
/// directory `name`, sorted.
fn runs_in(name: &str, at: &str) -> Vec<String> {
    let dir = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name)
        .join("work")
        .join(at);
    let mut found: Vec<String> = (std::fs::read_dir(dir).unwrap().flatten())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

#[test]
fn a_plan_reads_a_cells_strips_and_refuses_them_beside_the_flag() {
    let listed = |strips: Vec<cell_rust_proto::ledare::FillStrip>, top_to_bottom: bool| Cells {
        cells: vec![cell(
            "t",
            Geometry {
                strips,
                top_to_bottom,
                ..Default::default()
            },
        )],
        top: "t".to_string(),
        ..Default::default()
    };
    let strips = vec![
        fill_strip("a", -10_000, 0, Some(-5_000), None),
        fill_strip("b", 0, 20_000, Some(8_000), Some(9_001)),
    ];
    let planned = plans(&listed(strips.clone(), false), &package(true), true).unwrap();
    let plan = &planned["t"];
    assert_eq!(
        *plan,
        by_strips(vec![
            read_strip("a", -10_000, 0, Some(-5_000), None),
            read_strip("b", 0, 20_000, Some(8_000), Some(9_001)),
        ])
    );
    assert!(plan.top_to_bottom() && !plan.across_middle);
    assert_eq!(plan.frames_top_to_bottom(), ["b"]);
    let left_to_right = plan.left_to_right();
    assert!(!left_to_right.top_to_bottom());
    assert_eq!(
        left_to_right.strips[1],
        read_strip("b", 0, 20_000, Some(8_000), None)
    );
    // A cell with neither, as every layout of one frame: as before.
    let one = Plan {
        mirrored: true,
        across_middle: true,
        ..Plan::default()
    };
    assert!(one.top_to_bottom() && one.frames_top_to_bottom().is_empty());
    assert_eq!(
        one.left_to_right(),
        Plan {
            mirrored: true,
            ..Plan::default()
        }
    );
    // Where the fill isn't mirrored, the plan keeps the strips, for the run
    // to check against the box, and mirrors nothing by them.
    for (pair, pdk) in [(false, true), (true, false)] {
        let plan = plans(&listed(strips.clone(), false), &package(pair), pdk).unwrap()["t"].clone();
        assert_eq!(plan.strips.len(), 2);
        assert!(!plan.mirrored && !plan.top_to_bottom());
        assert!(plan.frames_top_to_bottom().is_empty());
    }
    let refused = |strips: Vec<cell_rust_proto::ledare::FillStrip>, top_to_bottom: bool| {
        let pairs = plans(&listed(strips.clone(), top_to_bottom), &package(true), true);
        let none = plans(&listed(strips, top_to_bottom), &package(false), true);
        assert_eq!(pairs, none);
        pairs.map(|_| ()).unwrap_err().0
    };
    assert_eq!(
        refused(strips.clone(), true),
        "t asks for its fill to be mirrored across its drawn box's middle row \
         (`Cell.top_to_bottom`, of a layout of one frame) and lists the strips of a layout of \
         several frames (`Cell.strips`), which the fill doesn't read together: a cell holds one \
         or the other"
    );
    assert_eq!(
        refused(vec![fill_strip("a", 0, 0, None, None)], false),
        "t's strip of the frame a spans from 0 to 0 nm, where a strip spans some width from \
         left to right"
    );
    assert_eq!(
        refused(vec![fill_strip("a", 0, 10_000, Some(10_000), None)], false),
        "t's strip of the frame a, from 0 to 10000 nm, is mirrored left to right about x = \
         10000 nm, which isn't inside it"
    );
    assert_eq!(
        refused(
            vec![
                fill_strip("a", 0, 10_000, None, None),
                fill_strip("b", 10_005, 20_000, None, None)
            ],
            false
        ),
        "t's strip of the frame a ends at 10000 nm and the next, the frame b's, starts at 10005 \
         nm, where each strip starts where the one before it ends"
    );
    assert_eq!(
        refused(
            vec![
                fill_strip("a", 0, 10_000, None, None),
                fill_strip("a", 10_000, 20_000, None, None)
            ],
            false
        ),
        "t lists two strips of the frame a"
    );
}

#[test]
fn each_strip_is_filled_about_its_own_lines_and_the_rest_beside_its_squares() {
    // The generator's squares: one of a's left of its axis, one of b's below
    // its axis height, and one of the rest's, in c. a's and b's come with
    // their images about their own lines, the rest's alone.
    let drawn = library(vec![strips_block()]);
    let a = (34, 4, -15_000, 4000, -14_000, 5000);
    let b = (34, 4, 2000, 1000, 3000, 2000);
    let c = (34, 4, 15_000, 3000, 16_000, 4000);
    let planned = BTreeMap::from([("t".to_string(), by_strips(three_strips()))]);
    let filled = filled_planned(
        "strips",
        &drawn,
        &[
            ("0_strip0_left_right", generated(&[a])),
            ("0_strip1_top_bottom", generated(&[b])),
            ("0_rest", generated(&[c])),
        ],
        &planned,
    )
    .expect("filled");
    let library = gds::read(&filled.gds).unwrap();
    let mut found: Vec<_> = (shapes_of(written(&library, "t_fill")).into_iter())
        .filter(|s| (s.0, s.1) == (34, 4))
        .collect();
    found.sort_unstable();
    let a_image = (34, 4, -6000, 4000, -5000, 5000);
    let b_image = (34, 4, 2000, 8000, 3000, 9000);
    let mut expected = vec![a, a_image, b, b_image, c];
    expected.sort_unstable();
    assert_eq!(found, expected);
    // A run of each strip's mirrored part, none of c's, and the rest's.
    assert_eq!(
        runs_in("strips", "0"),
        ["rest", "strip0_left_right", "strip1_top_bottom"]
    );
    // Each run's frame: the box and its images about the strip's lines, 40
    // um past them; the rest's, the box's.
    let frame_a = (-80_000, -40_000, 60_000, 50_000);
    let frame_box = (-60_000, -40_000, 60_000, 50_000);
    assert_eq!(runner_box("strips", "0/strip0_left_right"), Some(frame_a));
    assert_eq!(runner_box("strips", "0/strip1_top_bottom"), Some(frame_box));
    assert_eq!(runner_box("strips", "0/rest"), Some(frame_box));
    // Where m1 is filled (its block, 34/5): a's, left of its axis by half
    // the space, 25 nm, from the box's edge by the ring, 100 nm, as a seam's
    // 25 nm at its right edge, the band's image, is less; b's, 25 nm from
    // both seams, below its axis height by 25 nm, the ring above the box's
    // bottom.
    let blocks = |run: &str| given_on("strips", run, (34, 5));
    assert_eq!(
        blocks("0/strip0_left_right"),
        outside(frame_a, Some((-19_900, 100, -10_025, 9_900)))
    );
    assert_eq!(
        blocks("0/strip1_top_bottom"),
        outside(frame_box, Some((25, 100, 11_975, 4_975)))
    );
    // The rest: the box less its ring, less each mirrored part, and 25 nm on
    // each side of each seam.
    let mut rest = outside(frame_box, Some((-19_900, 100, 19_900, 9_900)));
    rest.extend([
        (-20_000, 0, 0, 10_000),
        (0, 0, 12_000, 10_000),
        (-25, 0, 25, 10_000),
        (11_975, 0, 12_025, 10_000),
    ]);
    assert_eq!(blocks("0/rest"), rest);
    // Of the diffusion fill, whose descriptor keeps no space, as sky130A's
    // layers don't: each seam blocked all the same, a grid step on each
    // side, 1 nm of this descriptor, which states no grid, so that no square
    // can stand across it.
    let mut rest = outside(frame_box, Some((-19_900, 100, 19_900, 9_900)));
    rest.extend([
        (-20_000, 0, 0, 10_000),
        (0, 0, 12_000, 10_000),
        (-1, 0, 1, 10_000),
        (11_999, 0, 12_001, 10_000),
    ]);
    assert_eq!(given_on("strips", "0/rest", (22, 6)), rest);
    // Beside each run, every square placed so far: a's and its image beside
    // b's, which don't reach above b's axis height, so stand unimaged; all
    // four beside the rest's.
    let squares = |found: &[(u16, u16, i32, i32, i32, i32)]| -> Vec<BoxNm> {
        let mut boxes: Vec<BoxNm> = (found.iter())
            .map(|&(_, _, x0, y0, x1, y1)| {
                (i64::from(x0), i64::from(y0), i64::from(x1), i64::from(y1))
            })
            .collect();
        boxes.sort_unstable();
        boxes
    };
    let sorted = |mut boxes: Vec<BoxNm>| {
        boxes.sort_unstable();
        boxes
    };
    assert_eq!(
        sorted(given_on("strips", "0/strip1_top_bottom", (34, 4))),
        squares(&[a, a_image])
    );
    assert_eq!(
        sorted(given_on("strips", "0/rest", (34, 4))),
        squares(&[a, a_image, b, b_image])
    );
    // Beside a's run, the image of t's shape about a's axis.
    assert_eq!(
        given_on("strips", "0/strip0_left_right", (1, 0)),
        [(-40_000, 0, 0, 10_000)]
    );
}

#[test]
fn strips_that_dont_span_the_box_or_an_axis_height_outside_it_are_refused() {
    let drawn = library(vec![strips_block()]);
    let mut short = three_strips();
    short[2].x1 = 19_000;
    let planned = BTreeMap::from([("t".to_string(), by_strips(short))]);
    assert_eq!(
        filled_planned("short_strips", &drawn, &[], &planned),
        Err(Failure::Fill(FillError(
            "t's strips span from -20000 to 19000 nm, where its drawn box spans from -20000 to \
             20000 nm: the first strip starts at the box's left edge and the last ends at its \
             right edge"
                .to_string()
        )))
    );
    let mut high = three_strips();
    high[1].twice_axis_y = Some(20_001);
    let planned = BTreeMap::from([("t".to_string(), by_strips(high))]);
    assert_eq!(
        filled_planned("high_strips", &drawn, &[], &planned),
        Err(Failure::Fill(FillError(
            "t's strip of the frame b is mirrored top to bottom about y = 10000.5 nm, which isn't \
             inside its drawn box's height, from 0 to 10000 nm"
                .to_string()
        )))
    );
}

#[test]
fn the_count_of_a_layout_of_several_frames_drops_its_strips_mirrors_top_to_bottom() {
    // t's fill as drawn: a's square and its image, b's and its image, and
    // the rest's; and with b's strip mirrored top to bottom no more, b mirrors
    // nothing, a's run and the rest's alone run, the rest's giving two.
    let at = directory("count_strips");
    let drawn = library(vec![strips_block()]);
    let a = (34, 4, -15_000, 4000, -14_000, 5000);
    let c = (34, 4, 15_000, 3000, 16_000, 4000);
    let d = (34, 4, 2000, 1000, 3000, 2000);
    let element =
        |&(l, dt, x0, y0, x1, y1): &(u16, u16, i32, i32, i32, i32)| square(l, dt, x0, y0, x1, y1);
    let filled = library(vec![
        strips_block(),
        structure(
            "t_fill",
            [
                a,
                (34, 4, -6000, 4000, -5000, 5000),
                (34, 4, 2000, 1000, 3000, 2000),
                (34, 4, 2000, 8000, 3000, 9000),
                c,
            ]
            .iter()
            .map(element)
            .collect(),
        ),
    ]);
    let planned = BTreeMap::from([("t".to_string(), by_strips(three_strips()))]);
    let counted = count_mirrored(
        &drawn.write().unwrap(),
        &filled.write().unwrap(),
        "drawn.gds",
        "filled.gds",
        &pruning_pdk(),
        &klayout_config(),
        &Tools {
            klayout: fake_klayout_by_path(
                &at,
                &[
                    ("axis_strip0_left_right", generated(&[a])),
                    ("axis_rest", generated(&[c, d])),
                ],
            ),
            magic: PathBuf::from("/no/magic"),
        },
        &planned,
        &Places {
            workdir: at.join("work"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    )
    .expect("counted");
    assert_eq!(
        counted.mirrored,
        FillMirrored {
            across_middle: true,
            frames: vec!["b".to_string()],
            layers: vec![MirroredLayer {
                layer: "m1".to_string(),
                across_middle: 5,
                across_axis: 4,
                ..Default::default()
            }],
            ..Default::default()
        }
    );
    assert_eq!(
        runs_in("count_strips", "axis"),
        ["rest", "strip0_left_right"]
    );
    // Strips mirrored left to right alone: no count.
    let mut across = three_strips();
    across[1].twice_axis_y = None;
    let planned = BTreeMap::from([("t".to_string(), by_strips(across))]);
    let none = count_mirrored(
        &drawn.write().unwrap(),
        &filled.write().unwrap(),
        "drawn.gds",
        "filled.gds",
        &pruning_pdk(),
        &klayout_config(),
        &Tools {
            klayout: PathBuf::from("/no/klayout"),
            magic: PathBuf::from("/no/magic"),
        },
        &planned,
        &Places {
            workdir: at.join("none"),
            pdk_root: at.clone(),
            runfiles: Vec::new(),
        },
    )
    .expect("nothing counted");
    assert_eq!(none.mirrored, FillMirrored::default());
}

#[test]
fn an_unmirrored_cells_strips_are_checked_against_its_box_and_filled_whole() {
    // t's fill isn't mirrored: its strips still have to span its box, and
    // where they do, its fill is the generator's own, one run, as before.
    let drawn = library(vec![strips_block()]);
    let mut short = three_strips();
    short[2].x1 = 19_000;
    let unmirrored = |strips: Vec<Strip>| Plan {
        strips,
        ..Plan::default()
    };
    let planned = BTreeMap::from([("t".to_string(), unmirrored(short))]);
    assert_eq!(
        filled_planned("unmirrored_short", &drawn, &[], &planned),
        Err(Failure::Fill(FillError(
            "t's strips span from -20000 to 19000 nm, where its drawn box spans from -20000 to \
             20000 nm: the first strip starts at the box's left edge and the last ends at its \
             right edge"
                .to_string()
        )))
    );
    let c = (34, 4, 15_000, 3000, 16_000, 4000);
    let planned = BTreeMap::from([("t".to_string(), unmirrored(three_strips()))]);
    let filled = filled_planned(
        "unmirrored",
        &drawn,
        &[("work_0", generated(&[c]))],
        &planned,
    )
    .expect("filled");
    let library = gds::read(&filled.gds).unwrap();
    let found: Vec<_> = (shapes_of(written(&library, "t_fill")).into_iter())
        .filter(|s| (s.0, s.1) == (34, 4))
        .collect();
    assert_eq!(found, [c]);
    assert!(runs_in("unmirrored", "0").is_empty());
}

#[test]
fn a_part_runs_the_generator_where_its_region_isnt_empty_however_narrow() {
    // e's strip, 50 nm wide at the box's left edge, mirrored left to right:
    // its region, inside the box's 100 nm ring, is empty on every layer, and
    // runs no generator. f's, 400 nm wide, narrower than any square, leaves
    // a region of 150 nm on m1 and 200 nm on the diffusion: the generator
    // runs there, and places what it can.
    let drawn = library(vec![strips_block()]);
    let strips = vec![
        read_strip("e", -20_000, -19_950, Some(-19_975), None),
        read_strip("f", -19_950, -19_550, Some(-19_750), None),
        read_strip("g", -19_550, 20_000, None, None),
    ];
    let planned = BTreeMap::from([("t".to_string(), by_strips(strips))]);
    filled_planned("narrow", &drawn, &[], &planned).expect("filled");
    assert_eq!(runs_in("narrow", "0"), ["rest", "strip1_left_right"]);
    assert_eq!(
        given_on("narrow", "0/strip1_left_right", (34, 5)),
        outside(
            (-99_500, -40_000, 60_000, 50_000),
            Some((-19_925, 100, -19_775, 9_900))
        )
    );
}
