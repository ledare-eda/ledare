// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The records of cells made up for them, on gf180mcuD's rules: the G13
//! findings and the cuts excepted from their end pads, which
//! g13_findings_test.py and excepted_end_pads_test.py held through main.py,
//! the end pads that a block's outcome and its statement record, and the
//! work that many placements and many ends cost. The cases that a
//! guideline's reader reads are guidelines/end_pads_fixtures_test.rs'.

use buffa::Message;
use cell_rust_proto::ledare::{
    Cell as CellMessage, EndPadOutcome, EndPadStatus, G13Line, Geometry, Library, NamedCut,
    Placement, Rect as RectMessage, RelaxationStatement, Shape as ShapeMessage, SubcellScope, cell,
};
use pdk_rust_proto::ledare::Pdk;

use super::*;

/// gf180mcuD's rules, from the descriptor that the build compiled.
fn gf180() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    let pdk = Pdk::decode_from_slice(&bytes).expect("the descriptor decodes");
    Tech::new(pdk).expect("the descriptor has layout rules")
}

fn reset() {
    COUNT.with(|c| c.set(0));
}

fn read() -> usize {
    COUNT.with(std::cell::Cell::get)
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn shape(layer: &str, r: Rect, net: &str) -> ShapeMessage {
    ShapeMessage {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(RectMessage {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn scoped(layer: &str, r: Rect, net: &str, scope: &str) -> ShapeMessage {
    ShapeMessage {
        scope: scope.to_string(),
        ..shape(layer, r, net)
    }
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn stated(nets: &[&str], layers: &[&str], why: &str, at: &[&str]) -> RelaxationStatement {
    RelaxationStatement {
        nets: strings(nets),
        layers: strings(layers),
        why: why.to_string(),
        at: strings(at),
        ..Default::default()
    }
}

fn named(via: &str, cut: ShapeMessage) -> NamedCut {
    NamedCut {
        via: via.to_string(),
        cut: MessageField::some(cut),
        ..Default::default()
    }
}

fn placement(name: &str, cell: &str, t: Transform) -> Placement {
    Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x: t.x,
        y: t.y,
        rotation: t.rotation,
        mirror: t.mirror,
        ..Default::default()
    }
}

fn outcome(
    cut: &ShapeMessage,
    metal: &str,
    status: EndPadStatus,
    why: &str,
    along: &str,
) -> EndPadOutcome {
    EndPadOutcome {
        cut: MessageField::some(cut.clone()),
        metal: metal.to_string(),
        status: status.into(),
        why: why.to_string(),
        along: along.to_string(),
        ..Default::default()
    }
}

/// The tree of the cells `cells`, the first the top, as a layout's action
/// writes them and the tree reads them.
fn tree(cells: Vec<(&str, Geometry)>) -> Tree {
    let library = Library {
        top: cells[0].0.to_string(),
        cells: cells
            .into_iter()
            .map(|(name, geometry)| CellMessage {
                name: name.to_string(),
                body: Some(cell::Body::Geometry(Box::new(geometry))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("the library is a tree")
}

fn turned(t: Transform, s: &ShapeMessage) -> ShapeMessage {
    let r = t.rect(&cell_tree::rect(s.rect.as_option()));
    ShapeMessage {
        rect: shape("", r, "").rect,
        ..s.clone()
    }
}

// An m3 line of `a`, which the cell's own drawing states and X1's copy on
// it doesn't (g13_findings_test.py).
fn g13_line(
    scope: &str,
    explanation: cell_rust_proto::ledare::RelaxedExplanation,
    why: &str,
) -> G13Line {
    G13Line {
        line: MessageField::some(scoped("m3", rect(0, -2000, 280, 2000), "a", scope)),
        target_width_nm: 310,
        drawn_width_nm: 280,
        explanation: explanation.into(),
        why: why.to_string(),
        kind: cell_rust_proto::ledare::RelaxedKind::RELAXED_WIDTH.into(),
        ..Default::default()
    }
}

fn g13_cell(findings: Vec<G13Line>) -> Tree {
    tree(vec![(
        "g13",
        Geometry {
            shapes: vec![shape("m3", rect(0, -2000, 280, 2000), "a")],
            g13_lines: findings,
            ..Default::default()
        },
    )])
}

/// A line of the cell's own and another drawing's on it are two findings,
/// each with its drawing and its own reason, whichever the cell recorded
/// first.
#[test]
fn two_drawings_findings_at_one_line_stay_two() {
    use cell_rust_proto::ledare::RelaxedExplanation;
    let own = || {
        g13_line(
            "",
            RelaxedExplanation::RELAXED_EXPLANATION_STATED,
            "measured load",
        )
    };
    let copy = || {
        g13_line(
            "X1",
            RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
            "",
        )
    };
    for findings in [vec![own(), copy()], vec![copy(), own()]] {
        let found = records(&g13_cell(findings), &gf180()).unwrap();
        let mut read: Vec<(&str, i32, &str)> = found
            .g13_lines
            .iter()
            .map(|f| (f.scope.as_str(), f.explanation.to_i32(), f.why.as_str()))
            .collect();
        read.sort_unstable();
        assert_eq!(
            read,
            [
                (
                    "",
                    RelaxedExplanation::RELAXED_EXPLANATION_STATED as i32,
                    "measured load"
                ),
                (
                    "X1",
                    RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED as i32,
                    ""
                ),
            ]
        );
    }
}

#[test]
fn a_finding_is_recorded_once() {
    use cell_rust_proto::ledare::RelaxedExplanation;
    let copy = || {
        g13_line(
            "X1",
            RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
            "",
        )
    };
    let found = records(&g13_cell(vec![copy(), copy()]), &gf180()).unwrap();
    let scopes: Vec<&str> = found.g13_lines.iter().map(|f| f.scope.as_str()).collect();
    assert_eq!(scopes, ["X1"]);
}

// An m2 line of `link` over two via1 cuts, the routing's via `va` having
// drawn the left one and no via that a statement names the right one
// (as excepted_end_pads_test.py drew it).
fn line() -> ShapeMessage {
    shape("m2", rect(0, 0, 2000, 280), "link")
}

fn named_cut() -> ShapeMessage {
    shape("via1", rect(0, 10, 260, 270), "link")
}

fn unnamed_cut() -> ShapeMessage {
    shape("via1", rect(1700, 10, 1960, 270), "link")
}

/// The cuts of the top that are excepted, each by its rectangle, with its
/// metal and the reason.
fn excepted(tree: &Tree) -> Vec<(Rect, String, String)> {
    excepted_end_pads(tree, &gf180(), 0)
        .unwrap()
        .into_iter()
        .map(|(k, metal, why)| (tree.cells()[0].rects[k], metal, why))
        .collect()
}

fn reason(r: &ShapeMessage, why: &str) -> (Rect, String, String) {
    (
        cell_tree::rect(r.rect.as_option()),
        "m2".to_string(),
        why.to_string(),
    )
}

fn line_and_cuts(stated: RelaxationStatement) -> Tree {
    tree(vec![(
        "excepted",
        Geometry {
            shapes: vec![line(), named_cut(), unnamed_cut()],
            named_cuts: vec![named("va", named_cut())],
            no_end_pads: vec![stated],
            ..Default::default()
        },
    )])
}

#[test]
fn a_statement_at_vias_excepts_their_cuts_alone() {
    let at_va = stated(&["link"], &["m2"], "the named via", &["va"]);
    assert_eq!(
        excepted(&line_and_cuts(at_va)),
        [reason(&named_cut(), "the named via")]
    );
    let whole = stated(&["link"], &["m2"], "every cut", &[]);
    assert_eq!(
        excepted(&line_and_cuts(whole)),
        [
            reason(&named_cut(), "every cut"),
            reason(&unnamed_cut(), "every cut")
        ]
    );
}

/// The cell's own cut, its via `va`'s, and a flattened subcell `first`'s,
/// its own via also named `va`, each excepted by the statement of the
/// drawing that drew it, whatever the names.
#[test]
fn each_drawing_excepts_its_own_cuts_alone() {
    let theirs = scoped("via1", rect(1700, 1010, 1960, 1270), "link", "first");
    let cell = tree(vec![(
        "excepted",
        Geometry {
            shapes: vec![line(), named_cut(), theirs.clone()],
            named_cuts: vec![named("va", named_cut())],
            no_end_pads: vec![stated(&["link"], &["m2"], "the cell's via", &["va"])],
            subcells: vec![SubcellScope {
                path: "first".to_string(),
                r#box: MessageField::some(proto_rect(&rect(1600, 900, 2100, 1400))),
                no_end_pads: vec![stated(&["link"], &["m2"], "the subcell's via", &["va"])],
                named_cuts: vec![named(
                    "va",
                    ShapeMessage {
                        scope: String::new(),
                        ..theirs.clone()
                    },
                )],
                ..Default::default()
            }],
            ..Default::default()
        },
    )]);
    assert_eq!(
        excepted(&cell),
        [
            reason(&named_cut(), "the cell's via"),
            reason(&theirs, "the subcell's via")
        ]
    );
}

/// A subcell `first` turned a quarter, mirrored or not: its via `va`'s
/// cut, which its scope records in its own frame, is excepted by its
/// statement where the turn puts it, and its other cut by nothing, though
/// the cell states every cut of link; with the scope's turn lost, its named
/// cut stands elsewhere, and its statement excepts nothing.
#[test]
fn a_turned_subcells_cuts_are_its_own_statements() {
    let own_named = shape("via1", rect(100, 10, 360, 270), "link");
    let other = shape("via1", rect(700, 10, 960, 270), "link");
    let turn = |x, y, rotation, mirror| Transform {
        x,
        y,
        rotation,
        mirror,
    };
    for t in [turn(3000, 1000, 90, true), turn(3000, 1000, 270, false)] {
        let theirs: Vec<ShapeMessage> = [&own_named, &other]
            .into_iter()
            .map(|s| ShapeMessage {
                scope: "first".to_string(),
                ..turned(t, s)
            })
            .collect();
        let placed = |frame: Transform| {
            tree(vec![(
                "excepted",
                Geometry {
                    shapes: [line(), named_cut()]
                        .into_iter()
                        .chain(theirs.clone())
                        .collect(),
                    named_cuts: vec![named("va", named_cut())],
                    no_end_pads: vec![stated(&["link"], &["m2"], "the cell's every cut", &[])],
                    subcells: vec![SubcellScope {
                        path: "first".to_string(),
                        x: frame.x,
                        y: frame.y,
                        rotation: frame.rotation,
                        mirror: frame.mirror,
                        r#box: MessageField::some(proto_rect(&rect(0, 0, 1000, 280))),
                        no_end_pads: vec![stated(&["link"], &["m2"], "the subcell's via", &["va"])],
                        named_cuts: vec![named("va", own_named.clone())],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            )])
        };
        assert_eq!(
            excepted(&placed(t)),
            [
                reason(&named_cut(), "the cell's every cut"),
                reason(&theirs[0], "the subcell's via")
            ]
        );
        let lost = turn(t.x, t.y, 0, t.mirror);
        assert_eq!(
            excepted(&placed(lost)),
            [reason(&named_cut(), "the cell's every cut")]
        );
    }
}

#[test]
fn a_statement_at_a_via_that_drew_no_cut_excepts_none() {
    let at_vb = stated(&["link"], &["m2"], "another via", &["vb"]);
    assert_eq!(excepted(&line_and_cuts(at_vb)), []);
}

fn cut() -> ShapeMessage {
    shape("via1", rect(100, 100, 360, 360), "n")
}

/// A via1 and a via2 at one box, both of n, whose statement of m2, a metal
/// of each, excepts both: each is recorded.
#[test]
fn stacked_cuts_are_each_stated() {
    let box_ = rect(100, 100, 360, 360);
    let top = tree(vec![(
        "top",
        Geometry {
            shapes: vec![
                shape("via1", box_, "n"),
                shape("via2", box_, "n"),
                shape("m2", rect(-1500, 90, 370, 370), "n"),
            ],
            no_end_pads: vec![stated(&["n"], &["m2"], "stacked", &[])],
            ..Default::default()
        },
    )]);
    let found = records(&top, &gf180()).unwrap();
    let mut layers: Vec<&str> = found
        .stated_no_end_pads
        .iter()
        .map(|s| s.cut.as_option().map_or("", |c| c.layer.as_str()))
        .collect();
    layers.sort_unstable();
    assert_eq!(layers, ["via1", "via2"]);
}

/// An outcome that its cell records with no direction, of a cell that
/// judged one end of its cut on m1, takes its end's, along x, which the
/// cell's own line draws; at a block's cut whose end the block draws, an
/// outcome of the cell's takes none, borrowing no end of another drawing's.
#[test]
fn an_outcome_takes_the_direction_of_its_drawings_end() {
    let m1 = || shape("m1", rect(-1500, 90, 370, 370), "n");
    let own = tree(vec![(
        "top",
        Geometry {
            shapes: vec![cut(), m1()],
            end_pad_outcomes: vec![outcome(
                &cut(),
                "m1",
                EndPadStatus::END_PAD_BLOCKED,
                "no room",
                "",
            )],
            ..Default::default()
        },
    )]);
    let found = records(&own, &gf180()).unwrap();
    let read: Vec<(&str, &str)> = found
        .end_pads
        .iter()
        .map(|o| (o.along.as_str(), o.scope.as_str()))
        .collect();
    assert_eq!(read, [("x", "")]);
    let parent = tree(vec![
        (
            "top",
            Geometry {
                placements: vec![placement("X1", "block", IDENTITY)],
                end_pad_outcomes: vec![outcome(
                    &cut(),
                    "m1",
                    EndPadStatus::END_PAD_BLOCKED,
                    "no room",
                    "",
                )],
                ..Default::default()
            },
        ),
        (
            "block",
            Geometry {
                shapes: vec![cut(), m1()],
                ..Default::default()
            },
        ),
    ]);
    let found = records(&parent, &gf180()).unwrap();
    let read: Vec<(&str, &str)> = found
        .end_pads
        .iter()
        .map(|o| (o.along.as_str(), o.scope.as_str()))
        .collect();
    assert_eq!(read, [("", "")]);
}

/// A placed block's cut, its m1 line ending at it along x, its statement
/// and its outcome: under the block they read along x, and under the cell
/// that places it turned a quarter along y, at the block's path.
#[test]
fn a_block_turned_a_quarter_turns_its_ends_directions() {
    let why = "the block's measured coupling";
    let top = tree(vec![
        (
            "top",
            Geometry {
                placements: vec![placement(
                    "X1",
                    "block",
                    Transform {
                        x: 0,
                        y: 0,
                        rotation: 90,
                        mirror: false,
                    },
                )],
                ..Default::default()
            },
        ),
        (
            "block",
            Geometry {
                shapes: vec![cut(), shape("m1", rect(-2000, 50, 410, 410), "n")],
                no_end_pads: vec![stated(&["n"], &["m1"], why, &[])],
                end_pad_outcomes: vec![outcome(
                    &cut(),
                    "m1",
                    EndPadStatus::END_PAD_STATED_NO_END_PADS,
                    why,
                    "x",
                )],
                ..Default::default()
            },
        ),
    ]);
    let found = records(&top, &gf180()).unwrap();
    let mut pads: Vec<(&str, &str, &str)> = found
        .end_pads
        .iter()
        .map(|o| (o.cell.as_str(), o.scope.as_str(), o.along.as_str()))
        .collect();
    pads.sort_unstable();
    assert_eq!(pads, [("block", "", "x"), ("top", "X1", "y")]);
    let mut landed: Vec<(&str, &str, &str)> = found
        .end_pad_landings
        .iter()
        .map(|x| (x.cell.as_str(), x.scope.as_str(), x.along.as_str()))
        .collect();
    landed.sort_unstable();
    assert_eq!(landed, [("block", "", "x"), ("top", "X1", "y")]);
}

/// A placement whose transform passes 64 bits is refused before anything
/// is recorded, and a landing moved past them where it is moved.
#[test]
fn a_placement_past_64_bits_is_refused() {
    let far = Transform {
        x: i64::MAX,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let top = tree(vec![
        (
            "top",
            Geometry {
                placements: vec![placement("X1", "mid", far)],
                ..Default::default()
            },
        ),
        (
            "mid",
            Geometry {
                placements: vec![placement("X2", "block", far)],
                ..Default::default()
            },
        ),
        (
            "block",
            Geometry {
                shapes: vec![cut()],
                ..Default::default()
            },
        ),
    ]);
    assert_eq!(records(&top, &gf180()), Err(Failure::Overflow));
    let edge = tree(vec![
        (
            "top",
            Geometry {
                placements: vec![placement("X1", "block", far)],
                ..Default::default()
            },
        ),
        (
            "block",
            Geometry {
                shapes: vec![cut()],
                no_end_pads: vec![stated(&[], &[], "any", &[])],
                ..Default::default()
            },
        ),
    ]);
    assert_eq!(records(&edge, &gf180()), Err(Failure::Overflow));
}

/// A block of a thousand metal shapes, one of them a least-width line,
/// placed a thousand times: its shapes are read once, at its first
/// placement, where the Python read them at each, a million.
#[test]
fn a_cell_placed_many_times_reads_its_shapes_once() {
    let n: i64 = 1000;
    let mut shapes: Vec<ShapeMessage> = (0..n)
        .map(|i| shape("m2", rect(i * 2000, 0, i * 2000 + 1000, 1000), "w"))
        .collect();
    shapes.push(shape("m2", rect(0, 5000, 5000, 5280), "n"));
    let placements: Vec<Placement> = (0..n)
        .map(|i| {
            placement(
                &format!("X{i}"),
                "block",
                Transform {
                    x: 0,
                    y: i * 10_000,
                    rotation: 0,
                    mirror: false,
                },
            )
        })
        .collect();
    let top = tree(vec![
        (
            "top",
            Geometry {
                placements,
                ..Default::default()
            },
        ),
        (
            "block",
            Geometry {
                shapes,
                ..Default::default()
            },
        ),
    ]);
    reset();
    let found = records(&top, &gf180()).unwrap();
    // The block's own line, and each placement's under the top.
    assert_eq!(found.unstated_least_widths.len(), n as usize + 1);
    // The block's shapes, by its least widths and its excepted cuts.
    assert_eq!(read(), 2 * (n as usize + 1));
}

/// A thousand cuts, each at the end of its own m1 line, each judged, beside
/// one m1 rectangle as long as the row: each end reads the metal near it,
/// where the Python's window from the widest rectangle held each cut to
/// every rectangle to its left, a million.
#[test]
fn each_end_reads_the_metal_near_it() {
    let n: i64 = 1000;
    let mut shapes = Vec::new();
    let mut outcomes = Vec::new();
    for i in 0..n {
        let x = i * 10_000;
        let c = shape("via1", rect(x + 100, 100, x + 360, 360), &format!("n{i}"));
        shapes.push(c.clone());
        shapes.push(shape(
            "m1",
            rect(x - 1500, 90, x + 370, 370),
            &format!("n{i}"),
        ));
        outcomes.push(outcome(
            &c,
            "m1",
            EndPadStatus::END_PAD_BLOCKED,
            "no room",
            "x",
        ));
    }
    shapes.push(shape(
        "m1",
        rect(-10_000, 50_000, n * 10_000, 50_300),
        "rail",
    ));
    let top = tree(vec![(
        "top",
        Geometry {
            shapes,
            end_pad_outcomes: outcomes,
            ..Default::default()
        },
    )]);
    reset();
    let found = records(&top, &gf180()).unwrap();
    assert_eq!(found.end_pads.len(), n as usize);
    assert_eq!(found.end_pad_landings.len(), n as usize);
    // The cell's shapes, twice, and the boxes and rectangles that each
    // cut's ends read, of the three levels of the metal's tree.
    assert!(read() >= n as usize);
    assert!(read() <= 100 * n as usize, "read {}", read());
}

/// A chain of 64 cells, each placing the next, placed a hundred times: each
/// record walks the placements again, holding one at a time, where holding
/// every one held 6,400 paths of up to 64 names each.
#[test]
fn a_deep_chain_placed_many_times_holds_one_path_at_a_time() {
    let depth = 64;
    let mut cells: Vec<(String, Geometry)> = vec![(
        "c0".to_string(),
        Geometry {
            shapes: vec![shape("m2", rect(0, 0, 280, 3000), "n")],
            ..Default::default()
        },
    )];
    for k in 1..depth {
        cells.push((
            format!("c{k}"),
            Geometry {
                placements: vec![placement("X", &format!("c{}", k - 1), IDENTITY)],
                ..Default::default()
            },
        ));
    }
    let top = Geometry {
        placements: (0..100)
            .map(|i| placement(&format!("X{i}"), &format!("c{}", depth - 1), IDENTITY))
            .collect(),
        ..Default::default()
    };
    let mut all = vec![("top".to_string(), top)];
    all.extend(cells.into_iter().rev());
    let read = tree(all.iter().map(|(n, g)| (n.as_str(), g.clone())).collect());
    PEAK.with(|peak| peak.set(0));
    let found = records(&read, &gf180()).unwrap();
    // The block's own line, and each of its 100 placements' under the top.
    assert_eq!(found.unstated_least_widths.len(), 101);
    assert_eq!(HELD.with(std::cell::Cell::get), 0);
    assert!(
        PEAK.with(std::cell::Cell::get) <= 2,
        "held {}",
        PEAK.with(std::cell::Cell::get)
    );
}

/// A block whose cut a statement excepts and whose pass judged it, placed
/// five hundred times: its metal is packed once, and the top's once, its
/// shapes read once, and each cut's ends read once of each, the block's
/// at its own frame and the top's at each placement, where packing either
/// at each placement would pack a thousand.
#[test]
fn a_block_placed_many_times_reads_its_metal_once() {
    let n: i64 = 500;
    let why = "the block's";
    let block = Geometry {
        shapes: vec![cut(), shape("m1", rect(-1500, 90, 370, 370), "n")],
        no_end_pads: vec![stated(&["n"], &["m1"], why, &[])],
        end_pad_outcomes: vec![outcome(
            &cut(),
            "m1",
            EndPadStatus::END_PAD_BLOCKED,
            "no room",
            "x",
        )],
        ..Default::default()
    };
    let top = Geometry {
        placements: (0..n)
            .map(|i| {
                placement(
                    &format!("X{i}"),
                    "block",
                    Transform {
                        x: i * 10_000,
                        y: 0,
                        rotation: 0,
                        mirror: false,
                    },
                )
            })
            .collect(),
        ..Default::default()
    };
    let placed = tree(vec![("top", top), ("block", block)]);
    reset();
    METALS.with(|c| c.set(0));
    MISSES.with(|c| c.set(0));
    let found = records(&placed, &gf180()).unwrap();
    // The block's statement once under itself and at each placement under
    // the top; its outcome at each placement under each.
    assert_eq!(found.stated_no_end_pads.len(), n as usize + 1);
    assert_eq!(found.end_pads.len(), 2 * n as usize);
    assert_eq!(METALS.with(std::cell::Cell::get), 2);
    assert_eq!(MISSES.with(std::cell::Cell::get), n as usize + 1);
    // The block's two shapes, by its least widths and its excepted cuts,
    // and the boxes and rectangles that each end read of its metal.
    assert!(read() > n as usize);
    assert!(read() <= 100 * (n as usize + 1), "read {}", read());
}

/// A parent bridge standing beyond the 2 um local end-pad search window still
/// connects a child cut's landing to its far-station metal (matching the
/// merged polygon that the DMF.5 deck reads), so sign-off preserves the
/// parent's recorded blocker rather than dropping it.
#[test]
fn remote_bridge_outside_local_window_preserves_end_pad_blocker() {
    let via = shape("via1", rect(-130, -130, 130, 130), "p");
    let child = Geometry {
        shapes: vec![
            via.clone(),
            shape("m1", rect(-190, -140, 190, 140), "p"),
            shape("m1", rect(-270, -2500, 270, -140), "p"),
            shape("m1", rect(620, -140, 1200, 140), "p"),
            shape("m1", rect(920, -2500, 1200, -140), "p"),
        ],
        ..Default::default()
    };
    let top = Geometry {
        shapes: vec![shape("m1", rect(270, -2500, 920, -2220), "p")],
        placements: vec![placement(
            "X1",
            "child",
            Transform {
                x: 0,
                y: 0,
                rotation: 0,
                mirror: false,
            },
        )],
        end_pad_outcomes: vec![outcome(
            &via,
            "m1",
            EndPadStatus::END_PAD_BLOCKED,
            "metal or cut spacing, or abutment",
            "x",
        )],
        ..Default::default()
    };
    let placed = tree(vec![("top", top), ("child", child)]);
    let found = records(&placed, &gf180()).unwrap();
    assert!(
        found.end_pads.iter().any(|e| e.cell == "top"
            && e.metal == "m1"
            && e.status.as_known() == Some(EndPadStatus::END_PAD_BLOCKED)
            && e.why == "metal or cut spacing, or abutment"),
        "expected top blocker to survive remote bridge: {:?}",
        found.end_pads
    );
    assert!(
        found
            .end_pad_landings
            .iter()
            .any(|l| l.cell == "top" && l.metal == "m1" && l.along == "x"),
        "expected top end_pad_landing across remote bridge: {:?}",
        found.end_pad_landings
    );
}

/// Unspecified and unrecognized wire `EndPadStatus` values count as padless
/// (their undirected end's direction is resolved from the cell's own metal,
/// and a parent covering the cut drops them from the parent's `end_pads`),
/// whereas `END_PAD_DRAWN` and `END_PAD_ALREADY_COVERED` count as padded.
#[test]
fn unspecified_and_unrecognized_end_pad_status_are_treated_as_padless() {
    let m1 = shape("m1", rect(-1500, 90, 370, 370), "n");
    for (status, want_padless) in [
        (EnumValue::Known(EndPadStatus::END_PAD_DRAWN), false),
        (
            EnumValue::Known(EndPadStatus::END_PAD_ALREADY_COVERED),
            false,
        ),
        (
            EnumValue::Known(EndPadStatus::END_PAD_STATUS_UNSPECIFIED),
            true,
        ),
        (EnumValue::Unknown(99), true),
    ] {
        let mut out = outcome(
            &cut(),
            "m1",
            EndPadStatus::END_PAD_STATUS_UNSPECIFIED,
            "",
            "",
        );
        out.status = status;
        let placed = tree(vec![(
            "top",
            Geometry {
                shapes: vec![cut(), m1.clone()],
                end_pad_outcomes: vec![out],
                ..Default::default()
            },
        )]);
        let found = records(&placed, &gf180()).unwrap();
        assert_eq!(found.end_pads.len(), 1, "{status:?}");
        // Undirected padless outcomes resolve their own end's direction ("x");
        // padded outcomes skip direction lookup and stay "".
        assert_eq!(
            found.end_pads[0].along,
            if want_padless { "x" } else { "" },
            "{status:?}"
        );
    }
}
