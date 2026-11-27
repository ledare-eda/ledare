// Tests of the crate `fill`: its pieces as fill.py computes them, and a
// fill of a library by a fake generator, whose output the test gives, as
// fill.py assembles it. fill_test.py and fill_pattern_test.py hold the
// program on the PDKs' own generators, and fill_parity.bzl every layout to
// fill.py's bytes.

use super::*;
use cell_rust_proto::ledare::{OpenLayers, Placement};
use circuit_rust_proto::ledare::{Intent, Module, Netlist, SymmetryPair, intent};
use pdk_rust_proto::ledare::{FillMark, GdsLayer, KlayoutFill, MagicKeepOut, Param};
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

fn spec(marks: Vec<FillMark>) -> Fill {
    Fill {
        generator: Some(generator::Generator::Klayout(Box::new(KlayoutFill {
            script: "fill.rb".to_string(),
            variables: vec![Param {
                name: "no_scribe_line".to_string(),
                value: "true".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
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
fn a_box_is_marked_but_what_it_leaves_open() {
    let fill = spec(vec![
        mark("Metal1_BLK", 34, &["m1"], false),
        mark("Both", 36, &["m2", "m3"], false),
        mark("COMP_BLK", 22, &[], true),
    ]);
    let open = |layers: &[&str]| Plan {
        open: layers.iter().map(|l| l.to_string()).collect(),
        ..Plan::default()
    };
    let names = |found: Vec<&FillMark>| found.iter().map(|m| m.name.clone()).collect::<Vec<_>>();
    assert_eq!(
        names(marks(&fill, &open(&[]), "c").unwrap()),
        ["Metal1_BLK", "Both", "COMP_BLK"]
    );
    assert_eq!(
        names(marks(&fill, &open(&["m1", "m2", "m3"]), "c").unwrap()),
        ["COMP_BLK"]
    );
    assert_eq!(
        marks(&fill, &open(&["m3"]), "c"),
        Err(FillError(
            "c leaves m3 open but not m2, which Both keeps the fill out of with it: leave all of \
             them open, or none"
                .to_string()
        ))
    );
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
    assert_eq!(bottom_up(&library, "A", &blocks), ["C", "D", "B", "A"]);
    // A cell that isn't a block is none of the order, though it is placed.
    let only: BTreeSet<&str> = ["B"].into_iter().collect();
    assert_eq!(bottom_up(&library, "A", &only), ["B", "A"]);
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
    let mut found: Vec<Vec<(i64, i64)>> = flat(&drawn, "A")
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
    assert!(flat(&library, "A").is_err());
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
        open_layers: vec![OpenLayers {
            layers: vec!["m4".to_string(), "m5".to_string()],
            why: "a parent routes over it".to_string(),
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
            open: ["m4", "m5"].into_iter().map(String::from).collect(),
            mirrored: true,
            across_middle: true,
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
    };
    let bytes = fill(
        &drawn.write().unwrap(),
        "t.gds",
        &pdk,
        &tools,
        &planned,
        &places,
    )
    .unwrap();
    let written = gds::read(&bytes).unwrap();
    let names: Vec<&str> = written.structures.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["child", "t", "child_fill", "t_fill"]);
    // Each block's cell places its fill last.
    for (cell, fill) in [("child", "child_fill"), ("t", "t_fill")] {
        let last = written
            .structures
            .iter()
            .find(|s| s.name == cell)
            .unwrap()
            .elements
            .last();
        assert!(
            matches!(last.map(|e| &e.kind), Some(ElementKind::Reference(r)) if r.structure == fill),
            "{cell}"
        );
    }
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
    };
    let drawn = library(vec![structure("a", vec![]), structure("b", vec![])]);
    let bytes = drawn.write().unwrap();
    assert_eq!(
        fill(&bytes, "x.gds", &pdk, &tools, &BTreeMap::new(), &places),
        Err(FillError(
            "none's descriptor names no fill generator".to_string()
        ))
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
            &tools,
            &BTreeMap::new(),
            &places
        ),
        Err(FillError("x.gds must have one top cell".to_string()))
    );
}

#[test]
fn a_mirrored_block_waits_for_its_port() {
    // Its fill, mirrored, is 10a-2's (proposals/layout_in_rust.md).
    let at = directory("mirrored");
    let drawn = library(vec![structure("t", vec![square(34, 0, 0, 0, 1000, 1000)])]);
    let pdk = Pdk {
        name: "gf180mcuD".to_string(),
        verification: pdk_rust_proto::ledare::Verification {
            fill: spec(vec![]).into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let planned: BTreeMap<String, Plan> = [(
        "t".to_string(),
        Plan {
            mirrored: true,
            ..Plan::default()
        },
    )]
    .into_iter()
    .collect();
    let tools = Tools {
        klayout: PathBuf::from("/no/klayout"),
        magic: PathBuf::from("/no/magic"),
    };
    let places = Places {
        workdir: at.join("work"),
        pdk_root: at.clone(),
    };
    assert_eq!(
        fill(
            &drawn.write().unwrap(),
            "t.gds",
            &pdk,
            &tools,
            &planned,
            &places
        ),
        Err(FillError(
            "t's fill is mirrored, which fill.py fills and this doesn't yet \
             (proposals/layout_in_rust.md, step 10a-2)"
                .to_string()
        ))
    );
}
