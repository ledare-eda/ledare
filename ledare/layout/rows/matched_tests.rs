// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The records of placed blocks' matched groups and channels, on
//! testdata/matched.txtpb's cells and matched_circuit.txtpb's host: a pair
//! placed in a row, mirrored and turned a quarter, its inputs on one net of
//! the layout's and its drains on another; inside wrap, mirrored and turned
//! there too, its nets joined there; and inside sub's subcell core, two
//! levels down, its inputs and drains tied too, beside sub's own MOSFET, sub
//! turned a half; placed first and then again at wider gaps; and
//! parallel, whose dummy's and parallel devices' fingers are channels that
//! no member holds.

use super::*;
use crate::declarations::Instances;
use crate::fixtures::{descriptor, matched, matched_modules};
use crate::messages::{gap_message, place, row_message, value_message};
use crate::native::{Native, StatedGap};
use crate::text::Value;
use buffa::MessageField;
use geometry::Transform;
use part_rust_proto::ledare::stick::Part;
use placed_rust_proto::ledare::rows as view;
use placement_rust_proto::ledare::rows as message;

#[test]
fn names_are_in_the_matching_tests_order() {
    // matching_rules.py's `natural`: letters before numbers, numbers by
    // their value, leading zeros aside.
    let mut names = vec!["M10", "M9", "MB2", "M1", "Ma", "M01", "X1/M2"];
    names.sort_by_cached_key(|n| natural(n));
    assert_eq!(names, ["M1", "M01", "M9", "M10", "MB2", "Ma", "X1/M2"]);
}

#[test]
fn a_block_inside_another_is_held_by_the_outer_and_a_subcells_by_itself() {
    let xc = Block::placed("XC");
    assert_eq!(
        Block::inside(Some(&xc), "X3"),
        Block {
            path: "XC/X3".into(),
            owner: "XC".into()
        }
    );
    let x1 = Block::inside(None, "X1");
    assert_eq!(x1, Block::placed("X1"));
    assert_eq!(
        Block::inside(Some(&Block::inside(Some(&x1), "X3")), "X5"),
        Block {
            path: "X1/X3/X5".into(),
            owner: "X1".into()
        }
    );
}

const PDK: &str = "gf180mcuD";

/// A row of cells named `name` of `cells`, mirrored and turned as given.
fn cells(name: &str, cells: &[&str], mirrored: &[&str], turned: &[(&str, i64)]) -> Native {
    Native::Instances(Instances {
        left: cells.iter().map(|c| c.to_string()).collect(),
        right: None,
        name: Value::from(name),
        mirrored: mirrored.iter().map(|c| c.to_string()).collect(),
        turned: turned.iter().map(|(c, d)| (c.to_string(), *d)).collect(),
        source: Some("host.stk:3".into()),
    })
}

/// host's subcell sub, which owns MH and XS, XS through its own subcell
/// core, which its drawing flattened into its cell.
fn sub() -> message::Subcell {
    let strings = |items: &[&str]| items.iter().map(|i| i.to_string()).collect();
    message::Subcell {
        part: MessageField::some(Part {
            name: "sub".into(),
            devices: strings(&["MH"]),
            instances: strings(&["XS"]),
            ports: strings(&["hd", "hg", "sp", "sx", "vss"]),
            subcells: strings(&["core"]),
            ..Default::default()
        }),
        cells: MessageField::some(matched(PDK, "host/sub", &["host/sub", "pair"])),
        ..Default::default()
    }
}

/// The request that places host's `frames`, each its name and its rows from
/// the top down, every gap auto: one frame of no name as `place_rows` places
/// it, or frames side by side, aligned at their tops, as `place_frames`
/// does, which places no row of cells yet.
fn request(frames: &[(&str, Vec<Native>)]) -> message::PlaceRequest {
    let modules = matched_modules();
    let several = frames.len() > 1;
    message::PlaceRequest {
        rules: MessageField::some(descriptor(PDK)),
        declarations: MessageField::some(message::Declarations {
            frames: frames
                .iter()
                .map(|(name, rows)| message::DeclaredFrame {
                    name: name.to_string(),
                    rows: rows.iter().map(row_message).collect(),
                    gaps: (1..rows.len())
                        .map(|_| gap_message(&StatedGap::AtLeast(0)))
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            gaps: (1..frames.len())
                .map(|_| gap_message(&StatedGap::AtLeast(0)))
                .collect(),
            align: if several {
                MessageField::some(value_message(&Value::from("top")))
            } else {
                MessageField::default()
            },
            ..Default::default()
        }),
        circuit: MessageField::some(modules["host"].clone()),
        cells: vec![
            matched(PDK, "pair", &["pair"]),
            matched(PDK, "parallel", &["parallel"]),
            matched(PDK, "wrap", &["wrap", "pair"]),
        ],
        modules: modules.into_values().filter(|m| m.name != "host").collect(),
        subcells: vec![sub()],
        ..Default::default()
    }
}

/// What `request` places, or its failure's words.
fn placed(request: &message::PlaceRequest) -> Result<message::Placed, String> {
    match place(request).result {
        Some(message::place_result::Result::Placed(placed)) => Ok(*placed),
        Some(message::place_result::Result::Problems(problems)) => Err(problems
            .failure
            .as_option()
            .map(|f| f.words.clone())
            .unwrap_or_else(|| format!("{problems:?}"))),
        None => panic!("no result"),
    }
}

/// The transform that `found` places its row's cell `name` by.
fn placement(found: &message::Placed, name: &str) -> Transform {
    let p = found
        .placed_rows
        .iter()
        .flat_map(|r| &r.placements)
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("{name} is placed"));
    Transform {
        x: p.x,
        y: p.y,
        rotation: p.rotation,
        mirror: p.mirror,
    }
}

fn rect(r: &cell_rust_proto::ledare::Rect) -> Rect {
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

fn rects(found: &[cell_rust_proto::ledare::Rect]) -> Vec<Rect> {
    found.iter().map(rect).collect()
}

/// pair's channels in its own coordinates: its dummy's, M1's and M2's.
fn pair_channels() -> (Rect, [Rect; 2], [Rect; 2]) {
    (
        Rect::new(-450, 0, -300, 500),
        [Rect::new(300, 0, 450, 500), Rect::new(750, 0, 900, 500)],
        [Rect::new(1800, 0, 1950, 500), Rect::new(2250, 0, 2400, 500)],
    )
}

/// `found` where `place` puts each, from the bottom left.
fn where_placed(found: &[Rect], place: &dyn Fn(&Rect) -> Rect) -> Vec<Rect> {
    let mut placed: Vec<Rect> = found.iter().map(place).collect();
    placed.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
    placed
}

/// host's rows, one frame's: XP, mirrored and turned a quarter, above
/// XA, above sub, turned a half. (Frames side by side place no row of
/// cells yet.)
fn host() -> Vec<(&'static str, Vec<Native>)> {
    vec![(
        "",
        vec![
            cells("r1", &["XP"], &["XP"], &[("XP", 90)]),
            cells("r2", &["XA"], &[], &[]),
            cells("r3", &["sub"], &[], &[("sub", 180)]),
        ],
    )]
}

/// A placed block's path, the cell that holds it, its row, and where its
/// cell's shapes stand in the layout.
type Placing<'a> = (&'a str, &'a str, &'a str, Box<dyn Fn(&Rect) -> Rect>);

/// That each record of `rows` is held within its own row's bound, every
/// channel of it within the bound's box, of a cell of the row's or of a
/// block inside a subcell of it.
fn held_by_their_rows_cells(rows: &view::Rows) {
    let cell = |row: &str, _instance: &str| -> Rect {
        let name = format!("row.{row}");
        let bound = rows
            .objects
            .iter()
            .find(|o| o.name == name)
            .unwrap_or_else(|| panic!("{name} is an object"));
        rect(bound.rect.as_option().expect("a bound's box"))
    };
    let within = |r: &Rect, b: &Rect| b.x0 <= r.x0 && r.x1 <= b.x1 && b.y0 <= r.y0 && r.y1 <= b.y1;
    let held = rows
        .matched_groups
        .iter()
        .flat_map(|g| &g.held)
        .map(|m| (&m.member, &m.row, &m.instance, &m.channels));
    let drawn = rows
        .placed_channels
        .iter()
        .map(|c| (&c.instance, &c.row, &c.instance, &c.channels));
    for (what, row, instance, channels) in held.chain(drawn) {
        let b = cell(row, instance);
        for r in rects(channels) {
            assert!(
                within(&r, &b),
                "{what}: {r:?} outside {instance}'s row's box {b:?}"
            );
        }
    }
}

#[test]
fn each_placed_blocks_group_is_recorded_with_its_gates_where_the_rows_put_them() {
    // XP in a row, XA's XP one level down, and XS inside sub's subcell
    // core: each group by its block's path, held by the cell of the row
    // that holds it, as the row's bound names its cells, its members'
    // channels through every transform that stands them, and their nets as
    // the layout names them: XA's XP's inn and y on wrap's w, and XP's and
    // XS's inputs and drains each on one net of host's, where M1 and M2
    // are one device's terminals, which only their block's own names tell
    // apart.
    let found = placed(&request(&host())).expect("host's rows place");
    let rows = found.rows.as_option().expect("rows");
    let names: Vec<&str> = rows
        .matched_groups
        .iter()
        .map(|g| g.group.as_str())
        .collect();
    assert_eq!(names, ["XA/XP/M1+M2", "XP/M1+M2", "XS/M1+M2"]);
    let wrap = Transform {
        x: 3000,
        y: 1000,
        rotation: 90,
        mirror: true,
    };
    // XS in core, and core in sub, which sub's cell holds composed.
    let in_core = Transform {
        x: 0,
        y: 2000,
        rotation: 270,
        mirror: false,
    };
    let core_in_sub = Transform {
        x: 1000,
        y: -500,
        rotation: 90,
        mirror: true,
    };
    let (xp, xa, xs) = (
        placement(&found, "XP"),
        placement(&found, "XA"),
        placement(&found, "sub"),
    );
    let at: [Placing<'_>; 3] = [
        (
            "XA/XP",
            "XA",
            "r2",
            Box::new(move |r| xa.rect(&wrap.rect(r))),
        ),
        ("XP", "XP", "r1", Box::new(move |r| xp.rect(r))),
        (
            "XS",
            "XS",
            "r3",
            Box::new(move |r| xs.rect(&core_in_sub.rect(&in_core.rect(r)))),
        ),
    ];
    let nets: [[&[&str]; 2]; 3] = [
        [
            &["XA/XP/tail", "in", "o2", "vss"],
            &["XA/XP/tail", "XA/w", "vss"],
        ],
        [
            &["XP/tail", "in", "o", "vss"],
            &["XP/tail", "in", "o", "vss"],
        ],
        [
            &["XS/tail", "sp", "sx", "vss"],
            &["XS/tail", "sp", "sx", "vss"],
        ],
    ];
    let (dummy, m1, m2) = pair_channels();
    for ((group, (path, owner, row, place)), nets) in rows.matched_groups.iter().zip(&at).zip(&nets)
    {
        assert_eq!(
            group.members,
            [format!("{path}/M1"), format!("{path}/M2")],
            "{}",
            group.group
        );
        assert!(group.no_unrelated_conductors && group.equal_metal_coverage);
        let [first, second] = group.held.as_slice() else {
            panic!("{}: two members held: {:?}", group.group, group.held);
        };
        for (member, (name, own, nets)) in [first, second]
            .into_iter()
            .zip([("M1", &m1, nets[0]), ("M2", &m2, nets[1])])
        {
            assert_eq!(member.member, format!("{path}/{name}"));
            assert_eq!(member.nets, nets, "{}", member.member);
            assert_eq!(
                (member.instance.as_str(), member.row.as_str()),
                (*owner, *row),
                "{}",
                member.member
            );
            assert_eq!(
                rects(&member.channels),
                where_placed(own, place.as_ref()),
                "{}",
                member.member
            );
        }
    }
    // Every channel that each block's cell draws, its dummy's among them,
    // by the cell that holds it; none of sub's own MH, which is host's.
    let owners: Vec<(&str, &str)> = rows
        .placed_channels
        .iter()
        .map(|c| (c.instance.as_str(), c.row.as_str()))
        .collect();
    assert_eq!(owners, [("XA", "r2"), ("XP", "r1"), ("XS", "r3")]);
    let every = [dummy, m1[0], m1[1], m2[0], m2[1]];
    for (c, (_, _, _, place)) in rows.placed_channels.iter().zip(&at) {
        assert_eq!(
            rects(&c.channels),
            where_placed(&every, place.as_ref()),
            "{}",
            c.instance
        );
    }
    // Each held by a cell of its own row's bound.
    held_by_their_rows_cells(rows);
}

#[test]
fn the_records_move_with_their_rows_when_placed_again() {
    // Placed again at wider gaps between the rows, each record stands
    // where its row moved it, held by a cell of its row's bound before and
    // after.
    let first = placed(&request(&host())).expect("host's rows place");
    let mut wider = request(&host());
    wider.again = MessageField::some(message::Again {
        at: MessageField::some(message::At {
            frames: vec![message::Gaps {
                nm: vec![2000, 1000],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    });
    let again = placed(&wider).expect("host's rows place again");
    let (before, after) = (
        first.rows.as_option().expect("rows"),
        again.rows.as_option().expect("rows"),
    );
    let moved = |row: &str| -> i64 {
        let of = |rows: &view::Rows| {
            rows.rows
                .iter()
                .find(|r| r.name == row)
                .expect("the row")
                .offset
        };
        of(after) - of(before)
    };
    // The rows moved apart: each by its own.
    assert_ne!(moved("r1"), moved("r2"));
    assert_ne!(moved("r2"), moved("r3"));
    held_by_their_rows_cells(before);
    held_by_their_rows_cells(after);
    assert_eq!(before.matched_groups.len(), 3);
    for (b, a) in before.matched_groups.iter().zip(&after.matched_groups) {
        assert_eq!((&b.group, &b.members), (&a.group, &a.members));
        for (m, n) in b.held.iter().zip(&a.held) {
            let dy = moved(&m.row);
            assert_eq!(
                rects(&n.channels),
                rects(&m.channels)
                    .iter()
                    .map(|r| r.moved(0, dy))
                    .collect::<Vec<Rect>>(),
                "{}",
                m.member
            );
        }
    }
    assert_eq!(before.placed_channels.len(), 3);
    for (b, a) in before.placed_channels.iter().zip(&after.placed_channels) {
        let dy = moved(&b.row);
        assert_eq!(
            rects(&a.channels),
            rects(&b.channels)
                .iter()
                .map(|r| r.moved(0, dy))
                .collect::<Vec<Rect>>(),
            "{}",
            b.instance
        );
    }
}

#[test]
fn a_dummys_and_parallel_devices_fingers_are_channels_that_no_member_holds() {
    // parallel: its dummy's finger and M3's and M4's, which are in parallel,
    // among its channels, seven in all; its group of M1 and M2, which
    // asks for equal metal coverage alone, held with their four; M3 and
    // M4's, which asks for neither, not recorded.
    let found =
        placed(&request(&[("", vec![cells("r1", &["XQ"], &[], &[])])])).expect("XQ's row places");
    let rows = found.rows.as_option().expect("rows");
    let [channels] = rows.placed_channels.as_slice() else {
        panic!("one cell's channels: {:?}", rows.placed_channels);
    };
    assert_eq!(channels.instance, "XQ");
    let xq = placement(&found, "XQ");
    let (dummy, m1, m2) = pair_channels();
    let parallel = [Rect::new(3300, 0, 3450, 500), Rect::new(3750, 0, 3900, 500)];
    let every: Vec<Rect> = [dummy]
        .into_iter()
        .chain(m1)
        .chain(m2)
        .chain(parallel)
        .collect();
    assert_eq!(
        rects(&channels.channels),
        where_placed(&every, &|r| xq.rect(r))
    );
    let [group] = rows.matched_groups.as_slice() else {
        panic!("one group: {:?}", rows.matched_groups);
    };
    assert_eq!(group.group, "XQ/M1+M2");
    assert!(group.equal_metal_coverage && !group.no_unrelated_conductors);
    let held: Vec<(&str, usize)> = group
        .held
        .iter()
        .map(|m| (m.member.as_str(), m.channels.len()))
        .collect();
    assert_eq!(held, [("XQ/M1", 2), ("XQ/M2", 2)]);
}

/// The netlist of the request's module `parallel`.
fn parallel_netlist(asked: &mut message::PlaceRequest) -> &mut circuit_rust_proto::ledare::Netlist {
    let module = asked.modules.iter_mut().find(|m| m.name == "parallel");
    match module.and_then(|m| m.body.as_mut()) {
        Some(module::Body::Netlist(netlist)) => netlist,
        _ => panic!("parallel's netlist"),
    }
}

/// XQ's row's request, parallel's M3 and M4 asking for no unrelated
/// conductors.
fn asking_for_m3_and_m4() -> message::PlaceRequest {
    let mut asked = request(&[("", vec![cells("r1", &["XQ"], &[], &[])])]);
    for i in &mut parallel_netlist(&mut asked).intents {
        if let Some(intent::Kind::Match(group)) = i.kind.as_mut()
            && group.members == ["M3", "M4"]
        {
            group.geometry.push(EnumValue::from(
                match_group::Geometry::NO_UNRELATED_CONDUCTORS,
            ));
        }
    }
    asked
}

#[test]
fn members_in_parallel_are_held_by_their_cells_record() {
    // As above, parallel's cell recording its fingers, M4's drawn left of
    // M3's, under the n implant: each member's gate is where the record says,
    // in the row that places XQ mirrored and turned.
    let mut asked = asking_for_m3_and_m4();
    asked.declarations.get_or_insert_default().frames[0].rows =
        vec![row_message(&cells("r1", &["XQ"], &["XQ"], &[("XQ", 90)]))];
    for d in &mut parallel_netlist(&mut asked).devices {
        if let Some(device::Kind::Mosfet(m)) = d.kind.as_mut() {
            m.polarity = circuit_rust_proto::ledare::Polarity::NMOS.into();
            m.device_class = "core".into();
        }
    }
    let library = asked.cells.iter_mut().find(|l| l.top == "parallel");
    let cell = &mut library.expect("parallel's cells").cells[0];
    let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) = cell.body.as_mut() else {
        panic!("parallel's geometry");
    };
    for d in &mut geometry.dummies {
        if let Some(device::Kind::Mosfet(m)) = d.kind.as_mut() {
            m.polarity = circuit_rust_proto::ledare::Polarity::NMOS.into();
            m.device_class = "core".into();
        }
    }
    let message = |r: Rect| cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    };
    geometry.shapes.push(cell_rust_proto::ledare::Shape {
        layer: "nplus".into(),
        rect: MessageField::some(message(Rect::new(-1000, -300, 4500, 800))),
        ..Default::default()
    });
    let (dummy, m1, m2) = pair_channels();
    let (m4, m3) = (Rect::new(3300, 0, 3450, 500), Rect::new(3750, 0, 3900, 500));
    let fingers = [
        (dummy, ""),
        (m1[0], "M1"),
        (m1[1], "M1"),
        (m2[0], "M2"),
        (m2[1], "M2"),
        (m4, "M4"),
        (m3, "M3"),
    ];
    geometry.fingers = (fingers.iter())
        .map(|&(at, device)| cell_rust_proto::ledare::DeviceRect {
            device: device.into(),
            rect: MessageField::some(message(at)),
            ..Default::default()
        })
        .collect();
    let found = placed(&asked).expect("XQ's row places");
    let rows = found.rows.as_option().expect("rows");
    let xq = placement(&found, "XQ");
    let held: Vec<(&str, Vec<Rect>)> = (rows.matched_groups.iter())
        .filter(|g| g.group == "XQ/M3+M4")
        .flat_map(|g| &g.held)
        .map(|m| (m.member.as_str(), rects(&m.channels)))
        .collect();
    assert_eq!(
        held,
        [("XQ/M3", vec![xq.rect(&m3)]), ("XQ/M4", vec![xq.rect(&m4)])]
    );
}

#[test]
fn a_member_whose_fingers_cant_be_told_apart_is_refused() {
    // parallel's M3 and M4 asking for no unrelated conductors, its cell
    // recording no finger: neither's finger is recognised as its own, so the
    // group can't be held.
    let words = placed(&asking_for_m3_and_m4()).expect_err("the group can't be held");
    assert!(
        words.starts_with("host.stk:3: instances('XQ', name='r1'): "),
        "{words}"
    );
    assert!(
        words.ends_with(
            "the matched group XQ/M3+M4 is recorded with its members' gates, for the lowering \
             that routes over them, but XQ/M3 has 1 finger in the schematic and 0 in its cell, \
             parallel, as fingers.py recognises a placed cell's fingers"
        ),
        "{words}"
    );
}

#[test]
fn a_subcells_own_devices_give_no_records() {
    // A row of cells of sub alone: its own MH is the layout's, whose
    // channel no record holds; XS's are all that it gives.
    let found =
        placed(&request(&[("", vec![cells("r1", &["sub"], &[], &[])])])).expect("sub's row places");
    let rows = found.rows.as_option().expect("rows");
    let owners: Vec<&str> = rows
        .placed_channels
        .iter()
        .map(|c| c.instance.as_str())
        .collect();
    assert_eq!(owners, ["XS"]);
    assert_eq!(rows.placed_channels[0].channels.len(), 5);
}
