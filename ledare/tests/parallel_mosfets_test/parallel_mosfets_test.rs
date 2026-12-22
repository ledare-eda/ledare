// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whose each finger of the fixtures' MOSFETs in parallel is, at coordinates
//! written here (docs/proposals/done/parallel_mosfets.md): the device that the
//! cell records drawing there (cell.proto's `fingers`), that of the card
//! that the extraction places there, by the block under test's places, and
//! that of the card's Monte Carlo unit. The gates, sources and drains can't
//! say, so a test that compared the three with each other alone would pass
//! where all were of the other device.

use std::collections::BTreeSet;
use std::path::PathBuf;

use buffa::Message;
use cell_tree::Tree;
use dut_rust_proto::ledare::dut::BlockUnderTest;
use extraction_rust_proto::ledare::Extraction;
use geometry::Rect;
use physical_interface_rust_proto::ledare::DrawingBindings;
use placed_passives::Walk;
use symmetry_report_rust_proto::ledare::SymmetryReport;

/// A fixture on a PDK, and each finger that it draws of a schematic device:
/// a point (nm) in its channel, in the top cell's frame, and the device by
/// its path.
type Case = (
    &'static str,
    &'static str,
    &'static [(i64, i64, &'static str)],
);

const CASES: [Case; 13] = [
    // MA's row above MB's, in a mirrored frame.
    (
        "halves",
        "gf180mcuD",
        &[
            (-400, 6400, "MA"),
            (400, 6400, "MA"),
            (-400, 1920, "MB"),
            (400, 1920, "MB"),
        ],
    ),
    (
        "halves",
        "sky130A",
        &[
            (-215, 4095, "MA"),
            (215, 4095, "MA"),
            (-215, 1155, "MB"),
            (215, 1155, "MB"),
        ],
    ),
    // M1's row, that of M2, twice as wide, and that of M3, twice as long,
    // from the top.
    (
        "unlike",
        "gf180mcuD",
        &[
            (-400, 13110, "M1"),
            (400, 13110, "M1"),
            (-400, 7675, "M2"),
            (400, 7675, "M2"),
            (-540, 2200, "M3"),
            (540, 2200, "M3"),
        ],
    ),
    (
        "unlike",
        "sky130A",
        &[
            (-215, 7530, "M1"),
            (215, 7530, "M1"),
            (-215, 4165, "M2"),
            (215, 4165, "M2"),
            (-290, 1145, "M3"),
            (290, 1145, "M3"),
        ],
    ),
    // MA left of MB in the subcell, which stands mirrored left to right and
    // then turned a quarter, so that MA is on top.
    (
        "turned",
        "gf180mcuD",
        &[
            (-140, 3575, "MA"),
            (-140, 2775, "MA"),
            (-140, 1975, "MB"),
            (-140, 1175, "MB"),
        ],
    ),
    (
        "turned",
        "sky130A",
        &[
            (-275, 1985, "MA"),
            (-275, 1555, "MA"),
            (-275, 1125, "MB"),
            (-275, 695, "MB"),
        ],
    ),
    // M1, M3 and M2 from the left, of which M1 and M2 are in parallel; and
    // the same block placed.
    (
        "bank",
        "gf180mcuD",
        &[
            (-2000, 980, "M1"),
            (-1200, 980, "M1"),
            (-400, 980, "M3"),
            (400, 980, "M3"),
            (1200, 980, "M2"),
            (2000, 980, "M2"),
        ],
    ),
    (
        "bank",
        "sky130A",
        &[
            (-1450, 525, "M1"),
            (-870, 525, "M1"),
            (-290, 525, "M3"),
            (290, 525, "M3"),
            (870, 525, "M2"),
            (1450, 525, "M2"),
        ],
    ),
    (
        "over_bank",
        "gf180mcuD",
        &[
            (-1815, 2210, "X1/M1"),
            (-1015, 2210, "X1/M1"),
            (-215, 2210, "X1/M3"),
            (585, 2210, "X1/M3"),
            (1385, 2210, "X1/M2"),
            (2185, 2210, "X1/M2"),
        ],
    ),
    (
        "over_bank",
        "sky130A",
        &[
            (-1425, 1190, "X1/M1"),
            (-845, 1190, "X1/M1"),
            (-265, 1190, "X1/M3"),
            (315, 1190, "X1/M3"),
            (895, 1190, "X1/M2"),
            (1475, 1190, "X1/M2"),
        ],
    ),
    // M1 left of M2 in the upper row, and M3 in the lower.
    (
        "mirror",
        "gf180mcuD",
        &[
            (-2000, 5875, "M1"),
            (-1200, 5875, "M1"),
            (-400, 5875, "M2"),
            (400, 5875, "M2"),
            (1200, 5875, "M2"),
            (2000, 5875, "M2"),
            (-2000, 2320, "M3"),
            (-1200, 2320, "M3"),
            (-400, 2320, "M3"),
            (400, 2320, "M3"),
            (1200, 2320, "M3"),
            (2000, 2320, "M3"),
        ],
    ),
    (
        "mirror",
        "sky130A",
        &[
            (-1450, 3545, "M1"),
            (-870, 3545, "M1"),
            (-290, 3545, "M2"),
            (290, 3545, "M2"),
            (870, 3545, "M2"),
            (1450, 3545, "M2"),
            (-1450, 1145, "M3"),
            (-870, 1145, "M3"),
            (-290, 1145, "M3"),
            (290, 1145, "M3"),
            (870, 1145, "M3"),
            (1450, 1145, "M3"),
        ],
    ),
    // The core MC's row above the thick-oxide MT's.
    (
        "classes",
        "gf180mcuD",
        &[
            (-610, 7265, "MC"),
            (610, 7265, "MC"),
            (-610, 2220, "MT"),
            (610, 2220, "MT"),
        ],
    ),
];

/// The bytes of `file`, which the package's build wrote.
fn bytes(file: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let package = std::env::var("PACKAGE").expect("the package's rlocation path");
    let path: PathBuf = (runfiles.rlocation(format!("{package}/{file}")))
        .unwrap_or_else(|| panic!("{file} is not in the runfiles"));
    std::fs::read(path).unwrap_or_else(|error| panic!("{file}: {error}"))
}

fn tree(block: &str, pdk: &str) -> Tree {
    Tree::read(bytes(&format!("{block}_{pdk}_cells.binpb")))
        .unwrap_or_else(|_| panic!("{block} on {pdk}: its cells don't decode"))
}

/// Each finger that `tree`'s cells record drawing, its channel in the top
/// cell's frame, with its device by its path, "" of a dummy's.
fn recorded(tree: &Tree) -> Vec<(Rect, String)> {
    let walk = Walk::of(tree);
    let mut found = Vec::new();
    for placement in walk.placements() {
        let stands = (walk.transform(placement)).expect("a placement within 64 bits");
        let fingers = (walk.fingers(placement, &stands)).expect("fingers within 64 bits");
        for (rect, device) in fingers {
            let name = match (&*placement.path, device) {
                ("", _) | (_, "") => device.to_owned(),
                (path, _) => format!("{path}/{device}"),
            };
            found.push((rect, name));
        }
    }
    found
}

fn holds(rect: &Rect, x: i64, y: i64) -> bool {
    rect.x0 <= x && x < rect.x1 && rect.y0 <= y && y < rect.y1
}

/// The one of `found` that `is` tells, of which there is no other.
fn only<T>(found: impl IntoIterator<Item = T>, is: impl Fn(&T) -> bool, what: &str) -> T {
    let mut found = found.into_iter().filter(is);
    let first = found.next().unwrap_or_else(|| panic!("{what}: none"));
    assert!(found.next().is_none(), "{what}: more than one");
    first
}

#[test]
fn each_finger_is_of_the_device_whose_row_draws_it() {
    for (block, pdk, expected) in CASES {
        let recorded = recorded(&tree(block, pdk));
        let extraction =
            Extraction::decode_from_slice(&bytes(&format!("{block}_{pdk}_extraction.binpb")))
                .expect("the extraction decodes");
        let under_test = BlockUnderTest::decode_from_slice(&bytes(&format!(
            "{block}_{pdk}_postlayout_simulations/block_under_test.binpb"
        )))
        .expect("the block under test decodes");
        let [annotated] = &under_test.dut.annotated[..] else {
            panic!("{block} on {pdk}: one module's fingers are placed");
        };
        let of_devices = recorded.iter().filter(|(_, device)| !device.is_empty());
        assert_eq!(of_devices.count(), expected.len(), "{block} on {pdk}");
        let mut units = BTreeSet::new();
        for &(x, y, device) in expected {
            let at = format!("{block} on {pdk} at ({x}, {y})");
            let (channel, drawn) = only(&recorded, |(rect, _)| holds(rect, x, y), &at);
            assert_eq!(drawn, device, "{at}: the cell's record");
            let point = only(
                &extraction.points,
                |point| holds(channel, point.x_nm, point.y_nm),
                &at,
            );
            let place = only(
                &annotated.places.places,
                |place| place.instance == point.device,
                &at,
            );
            assert_eq!(place.device, device, "{at}: the extracted card");
            let unit = only(
                &annotated.units.units,
                |unit| unit.instance == point.device,
                &at,
            );
            assert_eq!(unit.device, device, "{at}: the Monte Carlo unit");
            assert!(
                units.insert((device, unit.index)),
                "{at}: a unit of its own"
            );
        }
    }
}

/// The symmetry test compares `mirror`'s group whole, though two of its
/// members are in parallel: each member's drops on both nets, and the two's
/// coupling as one element's with M3's, all within their limits.
#[test]
fn a_mirror_with_members_in_parallel_is_compared() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let report = SymmetryReport::decode_from_slice(&bytes(&format!(
            "mirror_{pdk}_symmetry_report.binpb"
        )))
        .expect("the report decodes");
        let [group] = &report.groups[..] else {
            panic!("{pdk}: one group");
        };
        assert_eq!(group.not_checked, "", "{pdk}");
        let compared: Vec<_> = (group.rules.iter())
            .map(|r| (&*r.rule, &*r.not_checked, r.compared, r.shortfalls.len()))
            .collect();
        assert_eq!(
            compared,
            [
                ("wiring_drop_match", "", 6, 0),
                ("equal_coupling_per_unit", "", 2, 0)
            ],
            "{pdk}"
        );
        assert_eq!(group.rules[1].worst.member, "{M1+M2}", "{pdk}");
    }
}

/// The symmetry test compares the wiring to `halves`' MA with the wiring to
/// MB, by whose finger each card is, on each of the three nets that they
/// share: names of both would be their own mirror images, and compare nothing.
#[test]
fn the_wiring_of_parallel_halves_is_compared() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let report = SymmetryReport::decode_from_slice(&bytes(&format!(
            "halves_{pdk}_symmetry_report.binpb"
        )))
        .expect("the report decodes");
        assert_eq!(report.compared, 3, "{pdk}");
        assert!(report.mismatches.is_empty(), "{pdk}: {report:?}");
    }
}

/// The drawing's provenance names each half's gates and diffusion by the
/// half whose row draws them, MA's in the upper row and MB's in the lower.
#[test]
fn the_provenance_names_each_halfs_own_terminals() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let drawn = DrawingBindings::decode_from_slice(&bytes(&format!(
            "halves_{pdk}_drawing_bindings.binpb"
        )))
        .expect("the bindings decode");
        let recorded = recorded(&tree("halves", pdk));
        for (half, terminals) in [
            ("MA", ["MA.d", "MA.g", "MA.s"]),
            ("MB", ["MB.d", "MB.g", "MB.s"]),
        ] {
            let channels = recorded.iter().filter(|(_, device)| device == half);
            let row = Rect::bounding(channels.map(|(channel, _)| *channel)).expect("its fingers");
            let named: BTreeSet<&str> = (drawn.terminal_pieces.iter())
                .filter(|piece| matches!(piece.layer.as_str(), "diff" | "poly"))
                .filter(|piece| {
                    let rect = cell_tree::rect(piece.rect.as_option());
                    rect.y0 < row.y1 && row.y0 < rect.y1
                })
                .flat_map(|piece| piece.endpoints.iter().map(String::as_str))
                .collect();
            assert_eq!(named, BTreeSet::from(terminals), "{half} on {pdk}");
        }
    }
}

/// `classes`'s dummies, of one size and on vss, are told apart by the
/// markers over them alone: the cell reports two fingers of each class, and
/// its record names none of the four.
#[test]
fn dummies_of_two_classes_are_two_dummies() {
    let tree = tree("classes", "gf180mcuD");
    let dummies: Vec<_> = tree_fingers::dummies(&tree, 0)
        .into_iter()
        .map(|(_, m)| (m.device_class, m.fingers))
        .collect();
    assert_eq!(
        dummies,
        [("core".to_owned(), 2), ("thick_oxide".to_owned(), 2)]
    );
    let recorded = recorded(&tree);
    for (x, y) in [(-1830, 7265), (1830, 7265), (-1830, 2220), (1830, 2220)] {
        let at = format!("({x}, {y})");
        let (_, device) = only(&recorded, |(rect, _)| holds(rect, x, y), &at);
        assert_eq!(device, "", "{at}");
    }
}

/// The parent's net n crosses `bank` between M1's gates, not over them,
/// where it would stand but for the group's keep-off, which reads M1's and
/// M2's fingers by the placed cell's record. On gf180mcuD it goes 5 nm over
/// M1's channel, of the 1 % of a gate's area that MP.10 lets it.
#[test]
fn a_parents_routing_keeps_off_a_placed_groups_parallel_gates() {
    for (pdk, right_of_m1) in [("gf180mcuD", -1680), ("sky130A", -1350)] {
        let tree = tree("over_bank", pdk);
        let crossing: Vec<Rect> = (tree.flat(0))
            .map(|shape| shape.expect("a shape within 64 bits"))
            .filter(|shape| shape.message(&tree).net == "n")
            .map(|shape| shape.rect)
            .collect();
        assert_eq!(
            crossing.iter().map(|rect| rect.x0).min(),
            Some(right_of_m1),
            "{pdk}"
        );
        for (channel, device) in recorded(&tree) {
            for rect in &crossing {
                let over = rect.x1.min(channel.x1) - rect.x0.max(channel.x0);
                assert!(over <= 5, "{pdk}: n is {over} nm over a gate of {device}");
            }
        }
    }
}
