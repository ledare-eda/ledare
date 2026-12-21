// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the Python tests, which test the assembly through rows/native.py,
//! don't reach: a tap row's rail on a matched group's net, which
//! native_test once called by its private name, a reach's words and rows
//! where two tap rows hold a row alike (their hold is taps_tests.rs's), the
//! integer square root that a step's space reads, and the rows' own nets as
//! a caller that holds no declarations reads them (`own_nets_of`).

use super::*;
use crate::fixtures::varied;

fn tech(name: &str) -> Tech {
    varied(name, |_| {})
}

#[test]
fn a_matched_net_s_rail_grows_only_as_far_as_its_first_vias_need() {
    // On gf180mcuD a tap's rail on a matched group's net holds as many rows
    // of a first via1's cuts at the figure as of another's: the least,
    // 0.38 um, grows to 0.50 um for one, a stated 0.9 um to 1.02 um for
    // two, and 1.1 um, which holds two already, stays; others stay as
    // stated, and sky130A, which holds no figure, never grows them.
    let gf = tech("gf180mcuD");
    for (stated, matched, drawn) in [
        (0, true, 500),
        (900, true, 1020),
        (1100, true, 1100),
        (0, false, 0),
        (900, false, 900),
    ] {
        assert_eq!(
            rail_width(&gf, stated, matched, 380),
            Ok(drawn),
            "{stated} {matched}"
        );
    }
    assert_eq!(rail_width(&tech("sky130A"), 0, true, 320), Ok(0));
}

#[test]
fn equally_near_tap_rows_hold_a_row_by_the_lower_whatever_its_name() {
    // The lower tap row, "z", which names would order after the upper,
    // "a", holds the row: its reach is from "z".
    let hold = Hold {
        row: 1,
        lower: 0,
        upper: 1,
        slack: 1234,
        taps: vec![0],
        limit: 6000,
    };
    let names: Vec<String> = ["z", "row", "a"].iter().map(|n| n.to_string()).collect();
    let found = reaches_of(&tech("sky130A"), &[hold], &[0, 2000, 4000], &names);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].lower.as_str(), found[0].upper.as_str()),
        ("z", "row")
    );
    assert_eq!(found[0].most, 2000 + 1234);
    assert_eq!(
        found[0].reason,
        "row row within sky130A's latch-up distance, 6 um, of tap row z: z and row at most \
         1.234 um further apart than at their least"
    );
}

#[test]
fn a_ceiling_square_root_is_exact() {
    for square in [0, 1, 2, 3, 4, 5, 15, 16, 17, 99, 100, 101] {
        let root = ceil_sqrt(square);
        assert!(root * root >= square && (root == 0 || (root - 1) * (root - 1) < square));
    }
    let big = i128::from(i64::MAX) * i128::from(i64::MAX);
    assert_eq!(ceil_sqrt(big), i128::from(i64::MAX));
    assert_eq!(ceil_sqrt(big + 1), i128::from(i64::MAX) + 1);
}

mod rows_of_cells {
    //! A row of cells among the rows (`instance_row`): its pins as its
    //! contacts, its bound by layer, its cells' shapes on the routing's
    //! metals as objects, its placements, none of its cells'
    //! shapes among the rows', and its place among the rows, outside wells.

    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::declarations::Transistors;
    use crate::declarations::{Half, Pins};
    use crate::fixtures::{cell_modules, descriptor, inverter, libraries};
    use pdk_rust_proto::ledare::Pdk;

    /// Each placement's own digest, so that none lends another its
    /// measures.
    static PLACED: AtomicU64 = AtomicU64::new(0);

    fn cells_row(names: &[&str]) -> Native {
        Native::Instances(Instances {
            left: names.iter().map(|n| n.to_string()).collect(),
            right: None,
            name: Value::from("stages"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: Some("cells.stk:4".into()),
        })
    }

    fn tap(name: &str, net: &str) -> Native {
        Native::Cell(CellRow::Taps(Taps {
            name: name.to_string(),
            ..Taps::on(net)
        }))
    }

    fn mos(name: &str, device: &str, sd: &str) -> Native {
        Native::Cell(CellRow::Transistors(Transistors {
            name: name.to_string(),
            left: vec![device.to_string()],
            right: None,
            marks: Vec::new(),
            sd: Value::from(sd),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: None,
        }))
    }

    /// `place` called with what the placement is given on `pdk`: the
    /// fixtures' cells and modules, top's instances, and an inverter's
    /// MOSFETs, MP and MN.
    fn given<T>(pdk: &str, place: impl FnOnce(&Given<'_>) -> T) -> T {
        given_changed(pdk, "top", |_| {}, place)
    }

    /// `place` called as [`given`] calls it, but with `module`'s instances.
    fn given_in<T>(pdk: &str, module: &str, place: impl FnOnce(&Given<'_>) -> T) -> T {
        given_changed(pdk, module, |_| {}, place)
    }

    /// [`given_in`]'s, the fixtures' cells changed by `change`.
    fn given_changed<T>(
        pdk: &str,
        module: &str,
        change: impl FnOnce(&mut BTreeMap<String, cell_rust_proto::ledare::Library>),
        place: impl FnOnce(&Given<'_>) -> T,
    ) -> T {
        given_varied(pdk, |_| {}, module, change, place)
    }

    /// [`given_changed`]'s, the PDK's descriptor changed by `vary`.
    fn given_varied<T>(
        pdk: &str,
        vary: impl FnOnce(&mut Pdk),
        module: &str,
        change: impl FnOnce(&mut BTreeMap<String, cell_rust_proto::ledare::Library>),
        place: impl FnOnce(&Given<'_>) -> T,
    ) -> T {
        let tech = varied(pdk, vary);
        let modules = cell_modules();
        let instances: BTreeMap<String, circuit_rust_proto::ledare::Instance> =
            match &modules[module].body {
                Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) => netlist
                    .instances
                    .iter()
                    .map(|i| (i.name.clone(), i.clone()))
                    .collect(),
                _ => panic!("{module} has a netlist"),
            };
        let mut libraries = libraries(pdk);
        change(&mut libraries);
        let devices = inverter(&descriptor(pdk), 1);
        let given = Given {
            tech: &tech,
            least: LeastRows::default(),
            devices: &devices,
            grounds: &["vss".to_string()].into(),
            resistors: &BTreeMap::new(),
            capacitors: &BTreeMap::new(),
            diodes: &BTreeMap::new(),
            children: Children {
                instances: &instances,
                cells: &libraries,
                differing: &BTreeSet::new(),
                modules: &modules,
                subcells: &BTreeMap::new(),
                child_interfaces: None,
            },
            matched: &BTreeSet::new(),
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &BTreeMap::new(),
            uncontacted: &crate::uncontacted::Circuit::default(),
            script: false,
            rows: (0xce11, PLACED.fetch_add(1, Ordering::Relaxed)),
            fill_groups: &[],
            units: &BTreeMap::new(),
        };
        place(&given)
    }

    /// `rows` placed on `pdk` as one frame ([`given`]).
    fn placed(pdk: &str, rows: &[Native]) -> Placing<Placement> {
        given(pdk, |given| {
            super::place(given, rows, &[], None, &[], &[], &[], &[])
        })
    }

    #[test]
    fn a_wrong_gap_is_refused_at_the_source_of_the_row_above_it() {
        // The declarations hold no place of a gap's own, so its refusal
        // stands after the source of the row above it, where the diagram
        // declares it, and names that row and the gap.
        let at = |line: u32, row: Native| match row {
            Native::Cell(CellRow::Taps(t)) => Native::Cell(CellRow::Taps(Taps {
                source: Some(format!("inv.stk:{line}")),
                ..t
            })),
            Native::Cell(CellRow::Transistors(t)) => {
                Native::Cell(CellRow::Transistors(Transistors {
                    source: Some(format!("inv.stk:{line}")),
                    ..t
                }))
            }
            other => other,
        };
        let rows = [at(3, tap("ground", "vss")), at(4, mos("nmos", "MN", "up"))];
        let found = given("gf180mcuD", |given| {
            super::place(given, &rows, &[StatedGap::Nm(-1)], None, &[], &[], &[], &[])
        });
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("{found:?}");
        };
        assert_eq!(
            words,
            format!(
                "inv.stk:3: place_rows gaps must be nonnegative integer nanometres, or at_least \
                 them (auto, at_least(n)): the gap below {} is -1",
                rows[0].code()
            )
        );
    }

    #[test]
    fn rows_of_cells_abut_edge_to_edge_across_a_gap_pinned_at_0() {
        // Two rows of a unit each, its cell stating that it abuts at its
        // top and bottom, the upper turned by 180, so that its supply rail
        // and n-well, at its own top, meet the lower's at the seam: edge to
        // edge across a gap pinned at 0, its least as placed; across a free
        // gap, which a lowering may widen, apart by the rules between their
        // shapes.
        let row = |name: &str, instance: &str| {
            Native::Instances(Instances {
                left: vec![instance.to_string()],
                right: None,
                name: Value::from(name),
                mirrored: Vec::new(),
                turned: if name == "uppers" {
                    vec![(instance.to_string(), 180)]
                } else {
                    Vec::new()
                },
                source: Some("cells.stk:4".into()),
            })
        };
        let rows = [row("uppers", "X1"), row("floors", "X2")];
        for pdk in ["gf180mcuD", "sky130A"] {
            let place = |gap: StatedGap| {
                given_changed(
                    pdk,
                    "top",
                    |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                        let unit = libraries.get_mut("unit").expect("unit's Library");
                        let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) =
                            unit.cells[0].body.as_mut()
                        else {
                            panic!("unit's geometry");
                        };
                        geometry.abutting = [
                            circuit_rust_proto::ledare::port::Edge::TOP,
                            circuit_rust_proto::ledare::port::Edge::BOTTOM,
                        ]
                        .map(Into::into)
                        .to_vec();
                    },
                    |given| super::place(given, &rows, &[gap], None, &[], &[], &[], &[]),
                )
                .expect("placed")
            };
            let apart = |found: &Placement| found.rows[0].envelope.y0 - found.rows[1].envelope.y1;
            let pinned = place(StatedGap::Nm(0));
            assert_eq!(apart(&pinned), 0, "{pdk}");
            assert_eq!(
                pinned.least,
                [pinned.rows[0].offset - pinned.rows[1].offset],
                "{pdk}"
            );
            let free = place(StatedGap::AtLeast(0));
            assert!(apart(&free) > 0, "{pdk}");
        }
        // Unturned, the upper's ground rail would meet the lower's supply
        // rail at the seam: no abutting, and the rows stand apart by the
        // rules between their shapes, past the gap stated.
        let unturned = [
            Native::Instances(Instances {
                turned: Vec::new(),
                ..match &rows[0] {
                    Native::Instances(i) => i.clone(),
                    _ => unreachable!(),
                }
            }),
            rows[1].clone(),
        ];
        let found = given_changed(
            "sky130A",
            "top",
            |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                geometry_of(libraries, "unit").abutting = [
                    circuit_rust_proto::ledare::port::Edge::TOP,
                    circuit_rust_proto::ledare::port::Edge::BOTTOM,
                ]
                .map(Into::into)
                .to_vec();
            },
            |given| {
                super::place(
                    given,
                    &unturned,
                    &[StatedGap::Nm(0)],
                    None,
                    &[],
                    &[],
                    &[],
                    &[],
                )
            },
        );
        let found = found.expect("placed");
        assert!(found.rows[0].envelope.y0 > found.rows[1].envelope.y1);
    }

    #[test]
    fn rows_placed_again_at_a_wider_free_gap_keep_an_abutting_seam_closed() {
        // Two rows of units that abut, the upper turned by 180 so that their
        // supply rails meet, across a gap pinned at 0, and a row of a double
        // below them across a free gap, which the
        // lowering widens: placed again at the lowering's gaps, as its
        // drawing places them, the pinned gap still abuts, edge to edge,
        // and the free one stands as wide as the lowering made it.
        let row = |name: &str, instance: &str| {
            Native::Instances(Instances {
                left: vec![instance.to_string()],
                right: None,
                name: Value::from(name),
                mirrored: Vec::new(),
                turned: if name == "uppers" {
                    vec![(instance.to_string(), 180)]
                } else {
                    Vec::new()
                },
                source: Some("cells.stk:4".into()),
            })
        };
        let rows = [
            row("uppers", "X1"),
            row("floors", "X2"),
            row("doubles", "X3"),
        ];
        let stated = [StatedGap::Nm(0), StatedGap::AtLeast(0)];
        for pdk in ["gf180mcuD", "sky130A"] {
            let place = |gaps: &[StatedGap], stated: Option<&[StatedGap]>| {
                given_changed(
                    pdk,
                    "top",
                    |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                        geometry_of(libraries, "unit").abutting = [
                            circuit_rust_proto::ledare::port::Edge::TOP,
                            circuit_rust_proto::ledare::port::Edge::BOTTOM,
                        ]
                        .map(Into::into)
                        .to_vec();
                    },
                    |given| super::place(given, &rows, gaps, stated, &[], &[], &[], &[]),
                )
                .expect("placed")
            };
            let apart = |found: &Placement, k: usize| {
                found.rows[k].envelope.y0 - found.rows[k + 1].envelope.y1
            };
            let first = place(&stated, None);
            assert_eq!(apart(&first, 0), 0, "{pdk}");
            let wider = apart(&first, 1) + 500;
            let again = place(&[StatedGap::Nm(0), StatedGap::Nm(wider)], Some(&stated));
            assert_eq!((apart(&again, 0), apart(&again, 1)), (0, wider), "{pdk}");
        }
    }

    #[test]
    fn a_row_of_cells_alone_names_its_pins_and_draws_nothing_of_the_rows() {
        for pdk in ["gf180mcuD", "sky130A"] {
            let found = placed(pdk, &[cells_row(&["X1", "X2"])]).expect("placed");
            assert!(found.shapes.is_empty(), "{pdk}");
            assert!(found.owners.entries.is_empty(), "{pdk}");
            let [row] = found.rows.as_slice() else {
                panic!("one row");
            };
            assert_eq!(
                (row.rail.is_none(), row.clearance, row.offset),
                (true, 0, 0)
            );
            assert_eq!(
                row.nets,
                ["in", "mid", "out", "vdd", "vss"].map(String::from).into()
            );
            let mut contacts: Vec<(&str, &str, &str)> = row
                .contacts
                .iter()
                .map(|c| (c.name.as_str(), c.kind, c.shape.net.as_str()))
                .collect();
            contacts.sort();
            assert_eq!(
                contacts,
                [
                    ("stages.X1.a", "terminal", "in"),
                    ("stages.X1.vdd", "rail", "vdd"),
                    ("stages.X1.vss", "rail", "vss"),
                    ("stages.X1.y", "terminal", "mid"),
                    ("stages.X2.a", "terminal", "mid"),
                    ("stages.X2.vdd", "rail", "vdd"),
                    ("stages.X2.vss", "rail", "vss"),
                    ("stages.X2.y", "terminal", "out"),
                ]
            );
            // Left to right, each with its pin, its window its metal.
            let middles: Vec<i64> = row.contacts.iter().map(|c| c.shape.rect.cx()).collect();
            assert!(middles.is_sorted(), "{pdk}");
            for c in &row.contacts {
                assert_eq!(found.pins.get(&c.name), Some(&c.shape));
                assert_eq!(found.objects.get(&c.obstacle()), Some(&c.region));
                assert_eq!(c.region, c.shape.rect);
                assert_eq!(
                    found.anchors.get(&c.name).map(String::as_str),
                    Some("stages")
                );
            }
            // Its bound is its cells' box, standing for none of the
            // routing's metals.
            assert_eq!(found.objects.get("row.stages"), Some(&row.envelope));
            assert_eq!(row.active, row.envelope);
            let layers = found.object_layers.get("row.stages").expect("its layers");
            assert!(
                !layers.iter().any(|l| l.starts_with('m') && l.len() == 2),
                "{pdk}: {layers:?}"
            );
            // Its cells' shapes on the routing's metals are objects of the layout's nets, or of a cell's
            // own net's path, each of its cell, its m3's as before.
            let on_m3: Vec<(&str, &str)> = row
                .metal
                .iter()
                .filter(|(o, _)| found.object_layers.get(o) == Some(&vec!["m3".to_string()]))
                .map(|(o, n)| (o.split('.').nth(2).expect("its cell"), n.as_str()))
                .collect();
            assert_eq!(
                on_m3,
                [("X1", "X1/n"), ("X1", "mid"), ("X2", "X2/n"), ("X2", "out")]
            );
            for (object, _) in &row.metal {
                let on = found.object_layers.get(object).expect("its layers");
                assert!(
                    ["m1", "m2", "m3"].contains(&on[0].as_str()),
                    "{pdk}: {object} {on:?}"
                );
                assert!(
                    row.envelope
                        .contains(found.objects.get(object).expect("a rect"))
                );
            }
            // Its placements, left to right, the cells' boxes centred on the
            // axis.
            let placements: Vec<(&str, &str)> = row
                .placements
                .iter()
                .map(|p| (p.name.as_str(), p.cell.as_str()))
                .collect();
            assert_eq!(placements, [("X1", "unit"), ("X2", "unit")]);
            assert!(row.placements[0].transform.x < row.placements[1].transform.x);
            assert!(
                (row.envelope.x0 + row.envelope.x1).abs() < 2 * tech(pdk).grid(),
                "{pdk}"
            );
            assert!(
                found
                    .description
                    .contains("instances('X1 X2', name='stages'): active y = 0 to 2.4 um"),
                "{}",
                found.description
            );
        }
    }

    #[test]
    fn a_row_of_cells_stacks_among_the_rows_outside_wells() {
        for pdk in ["gf180mcuD", "sky130A"] {
            let found = placed(
                pdk,
                &[
                    tap("top", "vdd"),
                    mos("pmos", "MP", "down"),
                    cells_row(&["X1"]),
                    mos("nmos", "MN", "up"),
                    tap("ground", "vss"),
                ],
            )
            .expect("placed");
            let names: Vec<&str> = found.rows.iter().map(|r| r.name.as_str()).collect();
            assert_eq!(names, ["top", "pmos", "stages", "nmos", "ground"]);
            let cells = &found.rows[2];
            assert!(found.rows[1].envelope.y0 >= cells.envelope.y1, "{pdk}");
            assert!(cells.envelope.y0 >= found.rows[3].envelope.y1, "{pdk}");
            // Its placement moved up with it, its box's bottom where the
            // row's offset puts it.
            assert_eq!(cells.placements[0].transform.y, cells.offset, "{pdk}");
            assert_eq!(cells.envelope.y0, cells.offset, "{pdk}");
            // The PMOS row's well ends before it, as at a passive row.
            for well in found.shapes.iter().filter(|s| s.layer == "nwell") {
                assert!(!well.rect.overlaps(&cells.envelope), "{pdk} {}", well.rect);
            }
            // None of its cells' shapes is the rows'.
            assert!(
                !found
                    .shapes
                    .iter()
                    .any(|s| s.layer == "m3" && cells.envelope.contains(&s.rect)),
                "{pdk}"
            );
        }
    }

    fn ringed(name: &str, ring: &str, around: &str, net: &str) -> Native {
        Native::Cell(CellRow::Taps(Taps {
            name: name.to_string(),
            ring: ring.to_string(),
            around: around.to_string(),
            ..Taps::on(net)
        }))
    }

    #[test]
    fn a_row_of_cells_stands_in_no_guard_ring_after_its_own_source() {
        let refusal = |rows: &[Native]| match placed("sky130A", rows) {
            Err(Failure::Error(Error::Rows(words))) => words,
            found => panic!("a row of cells in a ring is refused: {found:?}"),
        };
        let opening = "cells.stk:4: instances('X1', name='stages'): it stands in ring";
        // Between a ring's taps, below its transistors.
        let words = refusal(&[
            ringed("top", "guard", "", "vss"),
            mos("nmos", "MN", "up"),
            cells_row(&["X1"]),
            ringed("bottom", "guard", "", "vss"),
        ]);
        assert_eq!(
            words,
            format!(
                "{opening} 'guard', between its tap rows, and a ring surrounds rows of \
                 transistors and taps alone: put it outside the ring"
            )
        );
        // Between an outer ring's top tap and its inner ring's, where the
        // rows of transistors and taps alone stand next to each other.
        let words = refusal(&[
            ringed("outer_top", "outer", "inner", "vdd"),
            cells_row(&["X1"]),
            ringed("inner_top", "inner", "", "vss"),
            mos("nmos", "MN", "up"),
            ringed("inner_bottom", "inner", "", "vss"),
            ringed("outer_bottom", "outer", "inner", "vdd"),
        ]);
        assert!(words.starts_with(&format!("{opening} 'outer'")), "{words}");
    }

    #[test]
    fn several_pins_of_a_port_are_each_a_contact_of_its_own() {
        // wide's two pins of a, on m2 and on m3 at one place, are two
        // contacts, in its cell's order, each with its pin and its support,
        // on the layout's net; its one pin of y keeps its port's name.
        let found = placed("sky130A", &[cells_row(&["X4"])]).expect("placed");
        let contacts: Vec<(&str, &str, &str)> = found.rows[0]
            .contacts
            .iter()
            .map(|c| {
                (
                    c.name.as_str(),
                    c.shape.layer.as_str(),
                    c.shape.net.as_str(),
                )
            })
            .collect();
        assert_eq!(
            contacts,
            [
                ("stages.X4.a.0", "m2", "in"),
                ("stages.X4.a.1", "m3", "in"),
                ("stages.X4.y", "m4", "out"),
            ]
        );
        let device_terminals: Vec<(&str, &str)> = found.rows[0]
            .contacts
            .iter()
            .map(|c| (c.device.as_str(), c.terminal.as_str()))
            .collect();
        assert_eq!(device_terminals, [("X4", "a"), ("X4", "a"), ("X4", "y")]);
        let (a0, a1) = (&found.rows[0].contacts[0], &found.rows[0].contacts[1]);
        assert_eq!(a0.shape.rect, a1.shape.rect);
        for c in [a0, a1] {
            assert_eq!(found.pins.get(&c.name), Some(&c.shape));
            assert_eq!(found.objects.get(&c.obstacle()), Some(&c.region));
        }
        assert_eq!(found.pins.entries.len(), 3);
    }

    #[test]
    fn a_cell_s_open_shapes_are_objects_of_their_layer_and_their_own_space() {
        let sky = tech("sky130A");
        let found = placed("sky130A", &[cells_row(&["X4"])]).expect("placed");
        let row = &found.rows[0];
        // An object's name, net, layers and spaces of its own.
        type Seen<'a> = (&'a str, &'a str, Vec<String>, Option<Vec<(String, i64)>>);
        let objects: Vec<Seen<'_>> = row
            .metal
            .iter()
            .map(|(name, net)| {
                (
                    name.as_str(),
                    net.as_str(),
                    found.object_layers.get(name).cloned().unwrap_or_default(),
                    found.object_spaces.get(name).cloned(),
                )
            })
            .collect();
        let m3 = sky.layer("m3").expect("m3");
        let m4 = sky.layer("m4").expect("m4");
        let on = |layer: &str| vec![layer.to_string()];
        let space = |layer: &str, nm: i64| Some(vec![(layer.to_string(), nm)]);
        assert_eq!(
            objects,
            [
                (
                    "metal.stages.X4.0",
                    "out",
                    on("m3"),
                    space("m3", m3.wide_space_nm)
                ),
                ("metal.stages.X4.1", "out", on("via3"), None),
                (
                    "metal.stages.X4.2",
                    "out",
                    on("m4"),
                    space("m4", m4.min_space_nm)
                ),
                (
                    "metal.stages.X4.3",
                    "in",
                    on("m2"),
                    space("m2", sky.layer("m2").expect("m2").min_space_nm)
                ),
                (
                    "metal.stages.X4.4",
                    "in",
                    on("m3"),
                    space("m3", m3.min_space_nm)
                ),
            ]
        );
        let bound = found
            .object_layers
            .get("row.stages")
            .expect("the bound's layers");
        assert!(!bound.iter().any(|l| l == "via3" || l == "m3"), "{bound:?}");
        assert!(found.no_layers.is_empty());
    }

    #[test]
    fn a_bound_stands_for_no_layer_on_a_descriptor_of_the_routing_s_layers_alone() {
        // sky130A's descriptor with no cut but via1 to via4, so that the
        // layers that its cuts join, and its conductors (`Tech::conductors`),
        // are m1 to m5 alone, m1 as a metal that via1 joins from below; and
        // with no electromigration limits, which name the cuts it lost: a
        // legal descriptor with nothing below the routing's metals, where a row
        // of cells' bound stands for no layer (`no_layers`), as an empty
        // `layers` would stand for every layer and keep the routing off the
        // whole row. Its cells' shapes on the routing's metals are still
        // objects of their layers.
        let routing = ["via1", "via2", "via3", "via4"];
        let metal_only = |pdk: &mut Pdk| {
            pdk.layout
                .get_or_insert_default()
                .cuts
                .retain(|c| routing.contains(&c.name.as_str()));
            pdk.signoff.get_or_insert_default().electromigration = Default::default();
        };
        let found = given_varied(
            "sky130A",
            metal_only,
            "top",
            |_| {},
            |given| super::place(given, &[cells_row(&["X4"])], &[], None, &[], &[], &[], &[]),
        )
        .expect("placed");
        assert_eq!(found.no_layers, BTreeSet::from(["row.stages".to_string()]));
        assert_eq!(found.object_layers.get("row.stages"), Some(&Vec::new()));
        assert!(
            found.rows[0]
                .metal
                .iter()
                .all(|(name, _)| found.object_layers.get(name).is_some_and(|l| !l.is_empty())),
            "{:?}",
            found.rows[0].metal
        );
        // On sky130A as it is, the bound stands for the layers below.
        let sky = placed("sky130A", &[cells_row(&["X4"])]).expect("placed");
        assert!(sky.no_layers.is_empty());
    }

    /// A frame of `rows` named `name`, of no gaps or images stated.
    fn frame(name: &str, rows: Vec<Native>) -> Option<Frame> {
        Some(Frame {
            name: name.to_string(),
            rows,
            gaps: Vec::new(),
            images: Vec::new(),
        })
    }

    /// `frames` placed side by side on `pdk`, aligned at their tops, with
    /// `meets`, of `module`'s instances.
    fn beside(
        pdk: &str,
        module: &str,
        frames: &[Option<Frame>],
        meets: &[Meet],
    ) -> Placing<Placement> {
        beside_lined(pdk, module, frames, meets, &[])
    }

    /// `frames` placed side by side as [`beside`] places them, with
    /// `line_ups` too.
    fn beside_lined(
        pdk: &str,
        module: &str,
        frames: &[Option<Frame>],
        meets: &[Meet],
        line_ups: &[LineUp],
    ) -> Placing<Placement> {
        given_in(pdk, module, |given| {
            place_frames(
                given,
                frames,
                &[],
                &Value::from("top"),
                &[],
                None,
                None,
                meets,
                line_ups,
            )
        })
    }

    /// Frame `k` of `placed`, frames side by side, as the facing reads it
    /// where it stands: its rows, its own shapes and its rows of cells'
    /// cells', as `place_frames` read it beside the frames before it.
    fn frame_alone(placed: &Placement, k: usize) -> Placement {
        let frame = &placed.frames[k];
        Placement {
            rows: (placed.rows.iter())
                .filter(|r| r.frame == frame.name)
                .cloned()
                .collect(),
            shapes: frame.shapes.clone(),
            cell_shapes: (placed.cell_shapes.iter())
                .filter(|c| frame.rows.contains(&c.row))
                .cloned()
                .collect(),
            ..placed.clone()
        }
    }

    #[test]
    fn frames_side_by_side_stand_as_far_apart_as_their_cells_shapes_ask() {
        for pdk in ["gf180mcuD", "sky130A"] {
            let found = beside(
                pdk,
                "top",
                &[
                    frame("left", vec![cells_row(&["X1"])]),
                    frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                ],
                &[],
            )
            .expect("frames side by side place a row of cells");
            let tech = tech(pdk);
            // The cells stand in the left frame, which their shapes span,
            // the instance placed once, as in one frame.
            let [left, right] = found.frames.as_slice() else {
                panic!("two frames");
            };
            assert_eq!(left.rows, vec!["stages".to_string()], "{pdk}");
            let placements: Vec<&str> = (found.rows.iter())
                .flat_map(|r| r.placements.iter().map(|p| p.name.as_str()))
                .collect();
            assert_eq!(placements, vec!["X1"], "{pdk}");
            assert!(!found.cell_shapes.is_empty(), "{pdk}");
            assert!(found.cell_shapes.iter().all(|c| c.row == "stages"), "{pdk}");
            let cells =
                devices::bounding(found.cell_shapes.iter().map(|c| c.shape.rect)).expect("a box");
            assert!(left.extent.contains(&cells), "{pdk}");
            // None of the cells' shapes is among the rows' own, which the
            // drawing step draws, as it places the cell.
            assert!(left.shapes.is_empty(), "{pdk}");
            // The right frame stands as near the left as the rules between
            // its shapes and the cells' allow, on the grid: there, they ask
            // nothing more, and a grid step nearer, they ask for a move.
            let here = frame_alone(&found, 0);
            let views = [facing_frame(&here, &[])];
            let there = frame_alone(&found, 1);
            let asked = |dx: i64| {
                placed::facing::clearance(
                    &tech,
                    LeastRows::default(),
                    &views,
                    &facing_frame(&shifted(&there, dx, 0), &[]),
                )
                .expect("the rules")
            };
            assert_eq!(asked(0), 0, "{pdk}");
            assert!(asked(-tech.grid()) > 0, "{pdk}");
            assert!(right.envelope.x0 > left.envelope.x1, "{pdk}");
        }
    }

    #[test]
    fn an_instance_is_placed_once_across_frames_side_by_side_too() {
        let found = beside(
            "sky130A",
            "top",
            &[
                frame("left", vec![cells_row(&["X1"])]),
                frame(
                    "right",
                    vec![match cells_row(&["X1"]) {
                        Native::Instances(i) => Native::Instances(Instances {
                            name: Value::from("again"),
                            ..i
                        }),
                        _ => unreachable!(),
                    }],
                ),
            ],
            &[],
        );
        assert_eq!(
            found,
            Err(Failure::Error(Error::Rows(
                "place_frames places X1 in two rows of cells; an instance is placed once"
                    .to_string()
            )))
        );
    }

    /// A frame of one row of cells, `row`, as `base`'s, its cells' shapes
    /// `shapes`, each its layer, its rectangle and its `exclude_fill`
    /// group, where they stand, and no shape of its own.
    fn marked(base: &Placement, row: &str, shapes: &[(&str, Rect, Option<usize>)]) -> Placement {
        let envelope = devices::bounding(shapes.iter().map(|(_, r, _)| *r)).expect("a box");
        Placement {
            rows: vec![Row {
                name: row.to_string(),
                offset: 0,
                envelope,
                ..base.rows[0].clone()
            }],
            shapes: Vec::new(),
            cell_shapes: (shapes.iter())
                .map(|&(layer, rect, group)| CellShape {
                    shape: Shape::new(layer, rect, ""),
                    row: row.to_string(),
                    group,
                })
                .collect(),
            ..base.clone()
        }
    }

    /// Frames side by side on gf180mcuD, bottoms aligned, of cells `X<k>` of
    /// modules `cell_<k>`, each drawing `cells[k]`, each a layer and a
    /// rectangle: frame `frame_<f>` holds a row of cells, `row_<k>`, of each
    /// cell of `frames[f]`, top to bottom, at least 5 um apart, but the cell
    /// `capacitor`, whose row is a row of a capacitor, `cap`, of C1, in its
    /// stead; the cells `grouped`, by index, of one `exclude_fill`, the
    /// capacitor's row among them; `gaps` between the frames, and placed
    /// again where a lowering's solve put them, each frame's rows' gaps `at`
    /// and the frames' gaps `apart`: the reviews of step 7's repeats
    /// (scratch/pr302_round3's `framed_placement`).
    struct Framed<'a> {
        cells: &'a [&'a [(&'a str, Rect)]],
        frames: &'a [&'a [usize]],
        capacitor: Option<usize>,
        grouped: &'a [usize],
        gaps: &'a [StatedGap],
    }

    impl Framed<'_> {
        fn placed(&self, at: Option<&[Vec<i64>]>, apart: Option<&[i64]>) -> Placing<Placement> {
            use crate::declarations::Capacitors;
            use buffa::MessageField;
            use cell_rust_proto::ledare as cell;
            use circuit_rust_proto::ledare as circuit;
            let tech = tech("gf180mcuD");
            let instance = |k: usize| format!("X{k}");
            let module = |k: usize| format!("cell_{k}");
            let mut libraries = BTreeMap::new();
            let mut modules = BTreeMap::new();
            let mut instances = BTreeMap::new();
            for (k, drawn) in self.cells.iter().enumerate() {
                if Some(k) == self.capacitor {
                    continue;
                }
                let shapes = (drawn.iter())
                    .map(|(layer, r)| cell::Shape {
                        layer: layer.to_string(),
                        rect: MessageField::some(cell::Rect {
                            x0: r.x0,
                            y0: r.y0,
                            x1: r.x1,
                            y1: r.y1,
                            ..Default::default()
                        }),
                        ..Default::default()
                    })
                    .collect();
                libraries.insert(
                    module(k),
                    cell::Library {
                        pdk: tech.name().into(),
                        top: module(k),
                        cells: vec![cell::Cell {
                            name: module(k),
                            body: Some(cell::cell::Body::Geometry(Box::new(cell::Geometry {
                                shapes,
                                ..Default::default()
                            }))),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                );
                modules.insert(
                    module(k),
                    circuit::Module {
                        name: module(k),
                        ..Default::default()
                    },
                );
                instances.insert(
                    instance(k),
                    circuit::Instance {
                        name: instance(k),
                        module: module(k),
                        ..Default::default()
                    },
                );
            }
            let row = |k: usize| {
                if Some(k) == self.capacitor {
                    return Native::Capacitors(Capacitors {
                        names: vec!["C1".to_string()],
                        name: Value::from("cap"),
                        contacts: Value::from("left"),
                        turned: Vec::new(),
                        source: None,
                    });
                }
                Native::Instances(Instances {
                    left: vec![instance(k)],
                    right: None,
                    name: Value::from(format!("row_{k}").as_str()),
                    mirrored: Vec::new(),
                    turned: Vec::new(),
                    source: None,
                })
            };
            let frames: Vec<Option<Frame>> = (self.frames.iter().enumerate())
                .map(|(f, held)| {
                    Some(Frame {
                        name: format!("frame_{f}"),
                        rows: held.iter().map(|&k| row(k)).collect(),
                        gaps: vec![StatedGap::AtLeast(5_000); held.len() - 1],
                        images: Vec::new(),
                    })
                })
                .collect();
            let groups = [FillGroup {
                instances: (self.grouped.iter())
                    .filter(|&&k| Some(k) != self.capacitor)
                    .map(|&k| instance(k))
                    .collect(),
                rows: (self.grouped.iter())
                    .filter(|&&k| Some(k) == self.capacitor)
                    .map(|_| "cap".to_string())
                    .collect(),
                source: None,
            }];
            let given = Given {
                tech: &tech,
                least: LeastRows::default(),
                devices: &Default::default(),
                grounds: &Default::default(),
                resistors: &Default::default(),
                capacitors: &Default::default(),
                diodes: &Default::default(),
                children: Children {
                    instances: &instances,
                    cells: &libraries,
                    differing: &Default::default(),
                    modules: &modules,
                    subcells: &Default::default(),
                    child_interfaces: None,
                },
                matched: &Default::default(),
                current: &[],
                single: &[],
                single_at: &[],
                untaken: &Default::default(),
                uncontacted: &Default::default(),
                script: false,
                rows: (0x302, PLACED.fetch_add(1, Ordering::Relaxed)),
                fill_groups: &groups,
                units: &Default::default(),
            };
            let heights;
            let at = match (at, apart) {
                (Some(at), _) => Some(at),
                (None, Some(_)) => {
                    heights = (self.frames.iter())
                        .map(|held| vec![5_000; held.len() - 1])
                        .collect::<Vec<_>>();
                    Some(heights.as_slice())
                }
                (None, None) => None,
            };
            place_frames(
                &given,
                &frames,
                self.gaps,
                &Value::from("bottom"),
                &[],
                at,
                apart,
                &[],
                &[],
            )
        }
    }

    /// The gaps between `placed`'s frames, between their envelopes.
    fn gaps_of(placed: &Placement) -> Vec<i64> {
        (placed.frames.windows(2))
            .map(|p| p[1].envelope.x0 - p[0].envelope.x1)
            .collect()
    }

    #[test]
    fn an_exclude_fill_whose_members_stand_in_two_frames_is_refused() {
        // A statement's members stand in one frame of frames side by side:
        // its box would join the frames across the gaps that the routing
        // moves, one box over every member where it names a passive row,
        // whatever stands between (the review of step 7's third round: a row
        // of a capacitor and a cell two frames apart, whose box overlapped
        // the middle frame's cell's exclusion, which `finish` refuses). So
        // is a statement of cells alone, whose box no rule can join two
        // frames by, which a statement for each frame draws alike.
        let r = Rect::new(0, 0, 5_000, 5_000);
        let cell: &[(&str, Rect)] = &[("ndmy", r), ("pmndmy", r)];
        let gaps = [StatedGap::AtLeast(30_000), StatedGap::AtLeast(30_000)];
        for (capacitor, members) in [(Some(0), "'cap'"), (None, "'X0', 'X2'")] {
            let found = Framed {
                cells: &[cell, cell, cell],
                frames: &[&[0], &[1], &[2]],
                capacitor,
                grouped: &[0, 2],
                gaps: &gaps,
            }
            .placed(None, None);
            let members = match capacitor {
                Some(_) => format!("'X2', {members}"),
                None => members.to_string(),
            };
            assert_eq!(
                found,
                Err(Failure::Error(Error::Rows(format!(
                    "place_frames: an `exclude_fill` of {members} has members in frames \
                     'frame_0' and 'frame_2', but a statement's members stand in one frame \
                     of frames side by side: the fill exclusion that it draws over them would \
                     join the frames across their gaps, which the routing moves; state one \
                     `exclude_fill` for each frame"
                ))))
            );
        }
    }

    #[test]
    fn a_groups_areas_in_two_rows_keep_the_other_frames_fill_exclusions_across() {
        // On gf180mcuD, whose NDMY shapes keep 20 um apart or merge (DE.4):
        // frame_0 holds a cell of an `exclude_fill` group in each of two
        // rows, a 5 um square over a 40 um bar, at least 5 um apart, over
        // which the group's statement draws one box; frame_1's marker of no
        // group stands high up. The box grows up as a lowering raises the
        // square's row, so frame_1's marker keeps the fill exclusion's
        // space from the band of the group's areas across, whatever their
        // heights: 20 um from the bar's end, where a box held by one row let
        // it stand 2.5 um away, and the box that a raised row grew came
        // 10.3 um from it, which `finish` refused (the review of step 7's
        // third round). Placed again with the square's row raised 10 um,
        // the gap holds, and the box that `finish` draws there keeps the
        // space.
        let r = Rect::new;
        let (top, base, high) = (
            r(0, 0, 5_000, 5_000),
            r(0, 0, 40_000, 5_000),
            r(0, 35_000, 5_000, 40_000),
        );
        let cells: &[&[(&str, Rect)]] = &[
            &[("ndmy", top), ("pmndmy", top)],
            &[("ndmy", base), ("pmndmy", base)],
            &[("ndmy", high), ("m1", top)],
        ];
        let gaps = [StatedGap::AtLeast(2_500)];
        let framed = Framed {
            cells,
            frames: &[&[0, 1], &[2]],
            capacitor: None,
            grouped: &[0, 1],
            gaps: &gaps,
        };
        let placed = framed.placed(None, None).expect("placed");
        assert_eq!(gaps_of(&placed), [20_000]);
        assert!(placed.frames.iter().all(|f| f.bridges.is_empty()));
        let raised = [vec![15_000], Vec::new()];
        let again = framed
            .placed(Some(&raised), Some(&[20_000]))
            .expect("placed again with the square's row raised");
        assert_eq!(gaps_of(&again), [20_000]);
        // The box that `finish` draws over the areas where they stand, and
        // frame_1's marker.
        let tech = tech("gf180mcuD");
        let areas: Vec<(usize, Rect)> = (again.cell_shapes.iter())
            .filter(|c| c.shape.layer == "pmndmy")
            .map(|c| (0, c.shape.rect))
            .collect();
        let [(_, drawn)] = placed::cell_rules::bridges(&tech, &areas)[..] else {
            panic!("one box over {areas:?}");
        };
        let marker = (again.cell_shapes.iter())
            .find(|c| c.row == "row_2" && c.shape.layer == "ndmy")
            .expect("frame_1's marker")
            .shape
            .rect;
        let square = u128::from(20_000_u64).pow(2);
        assert!(
            drawn.squared_distance(&marker).is_some_and(|d| d >= square),
            "{drawn:?} and {marker:?}"
        );
    }

    #[test]
    fn frames_keep_their_fill_exclusions_from_the_box_that_a_frames_group_draws() {
        // On gf180mcuD: frame `two`'s row of cells holds two cells of one
        // `exclude_fill` group, their stated areas 14 um apart, one tall and
        // one short, over which the group's statement draws one box, which
        // the frame holds, owned by its row; frame `four`'s marker of no
        // group high up faces the box beyond the short area but no marker:
        // it keeps the box's space, where its facing of the markers alone
        // would stand it nearer.
        let tech = tech("gf180mcuD");
        let base = placed("gf180mcuD", &[cells_row(&["X1"])]).expect("placed");
        let r = Rect::new;
        let (b, c, d) = (
            r(0, 0, 5_000, 55_000),
            r(19_000, 0, 24_000, 5_000),
            r(0, 50_000, 5_000, 55_000),
        );
        let two = marked(
            &base,
            "two",
            &[
                ("ndmy", b, Some(0)),
                ("pmndmy", b, Some(0)),
                ("ndmy", c, Some(0)),
                ("pmndmy", c, Some(0)),
            ],
        );
        let four = marked(&base, "four", &[("ndmy", d, None)]);
        assert_eq!(
            held_bridges(&tech, &two),
            vec![Bridge {
                layer: "ndmy".to_string(),
                rect: r(0, 0, 24_000, 55_000),
                group: 0,
                row: "two".to_string(),
            }]
        );
        let moved = [two];
        let held = given("gf180mcuD", |given| clearance(given, &moved, &four)).expect("rules");
        assert_eq!(held, c.x1 + 20_000);
        let views = [facing_frame(&moved[0], &[])];
        let alone = placed::facing::clearance(
            &tech,
            LeastRows::default(),
            &views,
            &facing_frame(&four, &[]),
        )
        .expect("rules");
        assert_eq!(alone, b.x1 + 20_000);
    }

    #[test]
    fn an_instance_is_placed_once() {
        assert_eq!(
            placed(
                "sky130A",
                &[
                    cells_row(&["X1", "X2"]),
                    Native::Instances(Instances {
                        name: Value::from("again"),
                        ..match cells_row(&["X2"]) {
                            Native::Instances(i) => i,
                            _ => unreachable!(),
                        }
                    }),
                ]
            ),
            Err(Failure::Error(Error::Rows(
                "place_rows places X2 in two rows of cells; an instance is placed once".to_string()
            )))
        );
    }

    /// The DAC's rows: its comparator, XC, over its arrays, XP | XN, XP
    /// mirrored.
    fn dac_rows() -> Vec<Native> {
        vec![
            Native::Instances(Instances {
                left: vec!["XC".into()],
                right: None,
                name: Value::from("comparator"),
                mirrored: Vec::new(),
                turned: Vec::new(),
                source: Some("dac.stk:3".into()),
            }),
            Native::Instances(Instances {
                left: vec!["XP".into()],
                right: Some(vec!["XN".into()]),
                name: Value::from("arrays"),
                mirrored: vec!["XP".into()],
                turned: Vec::new(),
                source: Some("dac.stk:4".into()),
            }),
        ]
    }

    /// The DAC's meets: each array's top under the comparator's input of
    /// its net.
    fn dac_meets() -> Vec<Meet> {
        let pins = |row: &str, half: Half, net: &str| Pins {
            row: row.to_string(),
            half,
            net: net.to_string(),
            filter: None,
        };
        [("topp", Half::Left), ("topn", Half::Right)]
            .into_iter()
            .map(|(net, half)| Meet {
                a: pins("comparator", Half::Whole, net),
                b: pins("arrays", half, net),
                source: Some("dac.stk:9".into()),
            })
            .collect()
    }

    /// `rows` of the DAC placed on `pdk`, `gaps` between them, with
    /// `meets`.
    fn dac(pdk: &str, rows: &[Native], gaps: &[StatedGap], meets: &[Meet]) -> Placing<Placement> {
        given_in(pdk, "dac", |given| {
            super::place(given, rows, gaps, None, &[], meets, &[], &[])
        })
    }

    #[test]
    fn a_meet_that_moves_abutting_halves_by_nothing_keeps_them_edge_to_edge() {
        // The arrays' halves abut at their own left edges, which stand at
        // the axis, their vss rails meeting there; the comparator's inputs
        // stand over the halves' columns, 350 nm either side of the axis,
        // so that the meets move the halves by 0 nm. Moved so, the halves
        // stand where they abut, edge to edge, as the first placement put
        // them, and keep no rule between them there.
        for pdk in ["gf180mcuD", "sky130A"] {
            let found = given_changed(
                pdk,
                "dac",
                |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                    geometry_of(libraries, "half").abutting =
                        vec![circuit_rust_proto::ledare::port::Edge::LEFT.into()];
                    let latch = geometry_of(libraries, "latch");
                    for (net, by) in [("inp", 200), ("inn", -200)] {
                        let at = latch
                            .shapes
                            .iter_mut()
                            .filter(|s| s.net == net)
                            .map(|s| s.rect.get_or_insert_default())
                            .chain(
                                latch
                                    .pins
                                    .iter_mut()
                                    .filter(|p| p.net == net)
                                    .map(|p| p.rect.get_or_insert_default()),
                            );
                        for rect in at {
                            rect.x0 += by;
                            rect.x1 += by;
                        }
                    }
                },
                |given| {
                    super::place(
                        given,
                        &dac_rows(),
                        &[StatedGap::Nm(0)],
                        None,
                        &[],
                        &dac_meets(),
                        &[],
                        &[],
                    )
                },
            )
            .expect("placed");
            // Each half's box from its own x = 0 out, the left mirrored:
            // both placed at x = 0, their boxes meeting at the axis.
            let at: Vec<(i64, bool)> = found.rows[1]
                .placements
                .iter()
                .map(|p| (p.transform.x, p.transform.mirror))
                .collect();
            assert_eq!(at, [(0, true), (0, false)], "{pdk}");
        }
    }

    #[test]
    fn a_meet_that_joins_its_cells_metal_into_wide_metal_is_refused() {
        // gf180mcuD's m5, wide from 10 um both ways: the comparator's inputs
        // each an m5 plate 11 um across and 5.5 tall at its bottom, a pin,
        // inp's with a narrow stub up and a pad of x 510 nm above it, past
        // MT.2a's 460 from a narrow plate; each array's top an m5 plate 11 um
        // across and 5.5 tall at its top, a pin. The meets join each input's
        // plate to its array's along their long edges, 11 by 11.5 um, wide
        // metal, which neither plate is alone: the stub would stand 510 nm
        // from the pad, under MT.2b's 600, which the comparator's cell never
        // kept. The meet is refused, at its source.
        let shape = |layer: &str, net: &str, r: cell_rust_proto::ledare::Rect| {
            cell_rust_proto::ledare::Shape {
                layer: layer.to_string(),
                net: net.to_string(),
                rect: buffa::MessageField::some(r),
                ..Default::default()
            }
        };
        let pin = |layer: &str, net: &str, r: cell_rust_proto::ledare::Rect| {
            cell_rust_proto::ledare::Pin {
                layer: layer.to_string(),
                net: net.to_string(),
                rect: buffa::MessageField::some(r),
                ..Default::default()
            }
        };
        // The inputs' plates `inp` and `inn` tall, the arrays' `top`.
        let plated = |inp: i64, inn: i64, top: i64| {
            move |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                let latch = geometry_of(libraries, "latch");
                latch.shapes.retain(|s| s.layer != "m3");
                latch.pins.retain(|p| p.layer != "m3");
                for (net, x0, x1, tall) in [("inp", -11500, -500, inp), ("inn", 500, 11500, inn)] {
                    latch.shapes.push(shape("m5", net, rect(x0, 0, x1, tall)));
                    latch.pins.push(pin("m5", net, rect(x0, 0, x1, tall)));
                }
                latch
                    .shapes
                    .push(shape("m5", "inp", rect(-6250, inp, -5750, inp + 500)));
                latch
                    .shapes
                    .push(shape("m5", "x", rect(-6250, inp + 1010, -5750, inp + 1500)));
                let half = geometry_of(libraries, "half");
                half.shapes.retain(|s| s.layer != "m3");
                half.pins.retain(|p| p.layer != "m3");
                half.shapes
                    .push(shape("m5", "top", rect(0, 300, 11000, 300 + top)));
                half.pins
                    .push(pin("m5", "top", rect(0, 300, 11000, 300 + top)));
            }
        };
        let place = |inp: i64, inn: i64, top: i64| {
            given_changed("gf180mcuD", "dac", plated(inp, inn, top), |given| {
                super::place(
                    given,
                    &dac_rows(),
                    &[StatedGap::Nm(0)],
                    None,
                    &[],
                    &dac_meets(),
                    &[],
                    &[],
                )
            })
        };
        let refused = |net: &str, half: &str, array: &str| {
            Err(Failure::Error(Error::Rows(format!(
                "dac.stk:9: meet(contact_set(comparator, \"{net}\"), contact_set({half}(arrays), \
                 \"{net}\")): where rows comparator and arrays meet, the metal of XC and {array} \
                 on m5 joins into wide metal, which the pieces of XC and {array} alone aren't: \
                 each cell keeps from its other metal only what its own pieces ask, and its \
                 margins by its own shapes"
            ))))
        };
        assert_eq!(place(5500, 5500, 5500), refused("topp", "left", "XP"));
        // Only the right-hand input's plate tall enough that its join is
        // wide: the right-hand meet is refused, whose pins are of it, not
        // the left-hand one, which the rows' first meet is.
        assert_eq!(place(3500, 5500, 5500), refused("topn", "right", "XN"));
        // Plates 4.5 um tall join 9.5 um up with the stub, narrow: they meet.
        let found = place(4500, 4500, 4500).expect("placed");
        assert_eq!(found.rows[1].envelope.y1, found.rows[0].envelope.y0);
    }

    #[test]
    fn rows_that_meets_join_into_wide_metal_together_are_refused_by_the_final_check() {
        // gf180mcuD's m5, wide from 10 um both ways: three rows of a cell
        // each, X1, X2 and X3, each an m5 plate of vss 11 um across and
        // 3.5 tall, its pin, and two meets, of the top row's to the middle
        // one's and of the middle's to the bottom's. Each meet joins two
        // plates 7 um tall, narrow, which its own check passes; the three
        // join 10.5 um tall, wide metal, which none of their cells held its
        // plate to. The check of the final geometry refuses it, at the first
        // meet whose pins are of it.
        let plate = |name: &str| cell_rust_proto::ledare::Library {
            cells: vec![cell_rust_proto::ledare::Cell {
                name: name.to_string(),
                body: Some(cell_rust_proto::ledare::cell::Body::from(
                    cell_rust_proto::ledare::Geometry {
                        shapes: vec![cell_rust_proto::ledare::Shape {
                            layer: "m5".to_string(),
                            net: "vss".to_string(),
                            rect: buffa::MessageField::some(rect(0, 0, 11000, 3500)),
                            ..Default::default()
                        }],
                        pins: vec![cell_rust_proto::ledare::Pin {
                            layer: "m5".to_string(),
                            net: "vss".to_string(),
                            rect: buffa::MessageField::some(rect(0, 0, 11000, 3500)),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                )),
                ..Default::default()
            }],
            top: name.to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        };
        let row = |name: &str, instance: &str| {
            Native::Instances(Instances {
                left: vec![instance.to_string()],
                right: None,
                name: Value::from(name),
                mirrored: Vec::new(),
                turned: Vec::new(),
                source: Some("plates.stk:2".into()),
            })
        };
        let meet = |a: &str, b: &str, line: usize| Meet {
            a: Pins {
                row: a.to_string(),
                half: Half::Whole,
                net: "vss".to_string(),
                filter: None,
            },
            b: Pins {
                row: b.to_string(),
                half: Half::Whole,
                net: "vss".to_string(),
                filter: None,
            },
            source: Some(format!("plates.stk:{line}")),
        };
        let place = |rows: &[Native], meets: &[Meet]| {
            given_changed(
                "gf180mcuD",
                "top",
                |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                    libraries.insert("unit".to_string(), plate("unit"));
                    libraries.insert("double".to_string(), plate("double"));
                },
                |given| {
                    let gaps = vec![StatedGap::Nm(0); rows.len() - 1];
                    super::place(given, rows, &gaps, None, &[], meets, &[], &[])
                },
            )
        };
        let three = [row("upper", "X1"), row("middle", "X2"), row("lower", "X3")];
        let meets = [meet("upper", "middle", 5), meet("middle", "lower", 6)];
        assert_eq!(
            place(&three, &meets),
            Err(Failure::Error(Error::Rows(
                "plates.stk:5: meet(contact_set(upper, \"vss\"), contact_set(middle, \"vss\")): \
                 where rows upper and middle meet, the metal of X1, X2 and X3 on m5 joins into \
                 wide metal, which the pieces of X1, X2 and X3 alone aren't: each cell keeps \
                 from its other metal only what its own pieces ask, and its margins by its own \
                 shapes"
                    .to_string()
            )))
        );
        // Two of the rows, one meet: 7 um tall, narrow, edge to edge.
        let found = place(&three[..2], &meets[..1]).expect("placed");
        assert_eq!(found.rows[0].envelope.y0, found.rows[1].envelope.y1);
    }

    #[test]
    fn rows_of_cells_that_meet_stand_edge_to_edge_their_pins_touching() {
        for pdk in ["gf180mcuD", "sky130A"] {
            let found = dac(pdk, &dac_rows(), &[StatedGap::Nm(0)], &dac_meets()).expect("placed");
            let [comparator, arrays] = found.rows.as_slice() else {
                panic!("two rows");
            };
            // The comparator on its own axis, the arrays' top at its bottom.
            assert_eq!(comparator.placements[0].transform.x, 0, "{pdk}");
            assert_eq!(arrays.envelope.y1, comparator.envelope.y0, "{pdk}");
            // The least that the lowering keeps the rows' offsets apart, the
            // arrays' height: no gap.
            assert_eq!(found.least, [arrays.envelope.height()], "{pdk}");
            // Each array's top pin under the comparator's input of its net,
            // touching it.
            let contact = |row: &Row, name: &str| {
                row.contacts
                    .iter()
                    .find(|c| c.name == name)
                    .unwrap_or_else(|| panic!("{name}"))
                    .shape
                    .rect
            };
            for (input, top) in [
                ("comparator.XC.inp", "arrays.XP.top"),
                ("comparator.XC.inn", "arrays.XN.top"),
            ] {
                let (a, b) = (contact(comparator, input), contact(arrays, top));
                assert!(a.touches(&b), "{pdk} {a} {b}");
                assert_eq!(a.x0 + a.x1, b.x0 + b.x1, "{pdk} {a} {b}");
            }
            // Without the meets, the arrays' columns keep m3's space across
            // a seam from the inputs' facing them, whatever their widths
            // (`seams`: sky130A's m3.3c, 400 nm, and on gf180mcuD the relaxed
            // space at which the layout draws m3, 310): a gap pinned at 0 is
            // then as far as the rules ask.
            let apart = dac(pdk, &dac_rows(), &[StatedGap::Nm(0)], &[]).expect("placed");
            let space = crate::seams::space(
                &tech(pdk),
                LeastRows::default(),
                "m3",
                "m3",
                &["m1", "m2", "m3"].into(),
            )
            .expect("m3's");
            assert_eq!(space, if pdk == "sky130A" { 400 } else { 310 }, "{pdk}");
            assert_eq!(
                apart.rows[0].envelope.y0 - apart.rows[1].envelope.y1,
                space,
                "{pdk}"
            );
        }
    }

    #[test]
    fn a_meet_across_a_gap_not_pinned_between_rows_not_neighbours_or_whose_pins_don_t_touch_is_refused()
     {
        let opening = "dac.stk:9: meet(contact_set(comparator, \"topp\"), \
                       contact_set(left(arrays), \"topp\")): ";
        let refusal =
            |rows: &[Native], gaps: &[StatedGap]| match dac("sky130A", rows, gaps, &dac_meets()) {
                Err(Failure::Error(Error::Rows(words))) => words,
                found => panic!("{found:?}"),
            };
        assert_eq!(
            refusal(&dac_rows(), &[StatedGap::AtLeast(0)]),
            format!(
                "{opening}the gap between rows comparator and arrays is auto, which a lowering \
                 may widen: a meet's pins join by touching, so pin that gap at 0"
            )
        );
        assert_eq!(
            refusal(&dac_rows(), &[StatedGap::Nm(100)]),
            format!(
                "{opening}XC's pin of topp and XP's of topp don't touch: rows comparator and \
                 arrays stand 100 nm apart, as the gap stated between them or the rules between \
                 their other shapes ask"
            )
        );
        let mut between = dac_rows();
        between.insert(1, tap("ground", "vss"));
        assert_eq!(
            refusal(&between, &[StatedGap::Nm(0), StatedGap::Nm(0)]),
            format!(
                "{opening}rows comparator and arrays aren't neighbours, so their pins can't \
                 touch: a meet joins the pins of two neighbouring rows"
            )
        );
        // Frames side by side: a meet joins two rows of one frame, and one
        // whose rows stand in two frames is refused, as the frames stand by
        // the rules between their shapes.
        let [comparator, arrays] = <[Native; 2]>::try_from(dac_rows()).expect("two rows");
        let found = beside(
            "sky130A",
            "dac",
            &[
                frame("upper", vec![comparator]),
                frame("lower", vec![arrays]),
            ],
            &dac_meets(),
        );
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("a meet across frames is refused: {found:?}");
        };
        assert_eq!(
            words,
            format!(
                "{opening}it joins row 'comparator' of frame 'upper' to row 'arrays' of frame \
                 'lower', but a meet joins two rows of one frame: frames side by side stand as \
                 far apart as the rules between their shapes ask, their cells' among them, so \
                 that no cell abuts another frame's; join the two by the routing, or place both \
                 rows in one frame"
            )
        );
    }

    #[test]
    fn a_meet_of_one_frame_s_rows_stands_beside_another_frame() {
        // The DAC's comparator over its arrays, their meets' pins touching,
        // as in one frame, in a frame beside one of a tap and a transistor.
        for pdk in ["gf180mcuD", "sky130A"] {
            let alone = dac(pdk, &dac_rows(), &[StatedGap::Nm(0)], &dac_meets())
                .expect("the DAC's rows placed alone");
            let found = given_in(pdk, "dac", |given| {
                place_frames(
                    given,
                    &[
                        Some(Frame {
                            name: "dac".to_string(),
                            rows: dac_rows(),
                            gaps: vec![StatedGap::Nm(0)],
                            images: Vec::new(),
                        }),
                        frame(
                            "beside",
                            vec![tap("ground", "vss"), mos("nmos", "MN", "up")],
                        ),
                    ],
                    &[],
                    &Value::from("top"),
                    &[],
                    None,
                    None,
                    &dac_meets(),
                    &[],
                )
            })
            .expect("a meet of one frame's rows placed beside another frame");
            // The DAC's frame stands first, where its rows stand alone, its
            // cells where the meets put them.
            let at = |placed: &Placement| -> Vec<(String, geometry::Transform)> {
                (placed.rows.iter())
                    .flat_map(|r| r.placements.iter())
                    .map(|p| (p.name.clone(), p.transform))
                    .collect()
            };
            let theirs: Vec<_> = at(&found)
                .into_iter()
                .filter(|(name, _)| name != "MN")
                .collect();
            assert_eq!(theirs, at(&alone), "{pdk}");
            assert_eq!(found.frames[0].offset, 0, "{pdk}");
        }
    }

    #[test]
    fn a_frame_of_cells_ties_its_substrate_with_a_tap_row_across_its_cells() {
        for pdk in ["gf180mcuD", "sky130A"] {
            let found =
                placed(pdk, &[cells_row(&["X1", "X2"]), tap("ground", "vss")]).expect("placed");
            let [cells, ground] = found.rows.as_slice() else {
                panic!("two rows");
            };
            assert!(cells.envelope.y0 >= ground.envelope.y1, "{pdk}");
            // Its tap and its rail across the cells.
            let rail = ground.rail.as_ref().expect("its rail").shape.rect;
            for spans in [ground.active, rail] {
                assert!(
                    spans.x0 <= cells.envelope.x0 && cells.envelope.x1 <= spans.x1,
                    "{pdk} {spans} {}",
                    cells.envelope
                );
            }
        }
        // A tap row of no transistor's bulk is a tie, on a ground port.
        let found = placed("sky130A", &[cells_row(&["X1"]), tap("top", "vdd")]);
        let Err(Failure::Problems { problems, .. }) = found else {
            panic!("a tap row of no ground beside cells is refused: {found:?}");
        };
        assert!(
            problems
                .iter()
                .any(|p| p.wrong == "vdd is the bulk of no transistor in the rows"),
            "{problems:?}"
        );
    }

    /// A row of cells named `name` of `names`, without an axis.
    fn named_row(name: &str, names: &[&str]) -> Native {
        match cells_row(names) {
            Native::Instances(i) => Native::Instances(Instances {
                name: Value::from(name),
                ..i
            }),
            _ => unreachable!(),
        }
    }

    /// A line-up of row `a`'s pins on `net` with row `b`'s, each whole,
    /// written at the diagram's line 9.
    fn lined(a: &str, b: &str, net: &str) -> LineUp {
        let pins = |row: &str| Pins {
            row: row.to_string(),
            half: Half::Whole,
            net: net.to_string(),
            filter: None,
        };
        LineUp {
            a: pins(a),
            b: pins(b),
            source: Some("cells.stk:9".into()),
        }
    }

    /// Twice the middle across of `row`'s contact `name`.
    fn twice_middle(row: &Row, name: &str) -> i64 {
        let found = row.contacts.iter().find(|c| c.name == name);
        let r = found.unwrap_or_else(|| panic!("{name}")).shape.rect;
        r.x0 + r.x1
    }

    #[test]
    fn a_tap_row_spans_a_row_of_cells_lined_up_past_the_others() {
        // X3, a double 4.5 um wide whose output pin spans it, over X4, a
        // wide cell 4 um wide whose output pin stands 0.9 to 1.3 um in:
        // centred, X4 stands within X3's span; lined up by their outputs,
        // past its right end, and the tap row, a substrate tie in a frame
        // of no transistors, spans the rows of cells where they stand.
        for pdk in ["gf180mcuD", "sky130A"] {
            let rows = [
                named_row("upper", &["X3"]),
                named_row("lower", &["X4"]),
                tap("ground", "vss"),
            ];
            let place = |line_ups: &[LineUp]| {
                given(pdk, |given| {
                    super::place(given, &rows, &[], None, &[], &[], line_ups, &[])
                })
            };
            let alone = place(&[]).expect("placed");
            let found = place(&[lined("upper", "lower", "out")]).expect("lined up");
            let [upper, lower, ground] = found.rows.as_slice() else {
                panic!("three rows");
            };
            assert_eq!(
                twice_middle(lower, "lower.X4.y"),
                twice_middle(upper, "upper.X3.y"),
                "{pdk}"
            );
            let across = |r: &Rect| (r.x0, r.x1);
            assert_eq!(
                across(&upper.envelope),
                across(&alone.rows[0].envelope),
                "{pdk}"
            );
            assert!(
                alone.rows[1].envelope.x1 <= alone.rows[0].envelope.x1,
                "{pdk}"
            );
            assert!(lower.envelope.x1 > upper.envelope.x1, "{pdk}");
            let rail = ground.rail.as_ref().expect("its rail").shape.rect;
            for spans in [ground.active, rail] {
                assert!(
                    spans.x0 <= upper.envelope.x0.min(lower.envelope.x0)
                        && lower.envelope.x1 <= spans.x1,
                    "{pdk} {spans} {}",
                    lower.envelope
                );
            }
            assert!(ground.active.x1 > alone.rows[2].active.x1, "{pdk}");
        }
    }

    #[test]
    fn a_line_up_places_rows_that_aren_t_neighbours_either_way_up_across_a_free_gap() {
        // A row between them, no gap pinned, and `b` above `a` or below it:
        // a meet of the same pins is refused, a line-up places them.
        let rows = [
            named_row("upper", &["X3"]),
            named_row("middle", &["X1"]),
            named_row("lower", &["X4"]),
        ];
        for (a, b) in [("upper", "lower"), ("lower", "upper")] {
            let found = given("sky130A", |given| {
                super::place(
                    given,
                    &rows,
                    &[],
                    None,
                    &[],
                    &[],
                    &[lined(a, b, "out")],
                    &[],
                )
            })
            .expect("lined up");
            assert_eq!(
                twice_middle(&found.rows[0], "upper.X3.y"),
                twice_middle(&found.rows[2], "lower.X4.y"),
                "{b} moved"
            );
        }
        let lined = lined("upper", "lower", "out");
        let meet = Meet {
            a: lined.a,
            b: lined.b,
            source: lined.source,
        };
        let found = given("sky130A", |given| {
            super::place(given, &rows, &[], None, &[], &[meet], &[], &[])
        });
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("a meet of rows that aren't neighbours is refused: {found:?}");
        };
        assert!(words.contains("aren't neighbours"), "{words}");
    }

    #[test]
    fn a_line_up_places_a_row_within_one_frame_of_several_and_not_across_two() {
        // As in one frame, beside a frame of a tap and a transistor.
        for pdk in ["gf180mcuD", "sky130A"] {
            let cells = || vec![named_row("upper", &["X3"]), named_row("lower", &["X4"])];
            let line_ups = [lined("upper", "lower", "out")];
            let alone = given(pdk, |given| {
                super::place(given, &cells(), &[], None, &[], &[], &line_ups, &[])
            })
            .expect("one frame");
            let found = beside_lined(
                pdk,
                "top",
                &[
                    frame("cells", cells()),
                    frame(
                        "beside",
                        vec![tap("ground", "vss"), mos("nmos", "MN", "up")],
                    ),
                ],
                &[],
                &line_ups,
            )
            .expect("a line-up of one frame's rows placed beside another frame");
            let at = |placed: &Placement| -> Vec<(String, i64)> {
                (placed.rows.iter())
                    .flat_map(|r| r.placements.iter())
                    .filter(|p| p.name != "MN")
                    .map(|p| (p.name.clone(), p.transform.x))
                    .collect()
            };
            assert_eq!(at(&found), at(&alone), "{pdk}");
            assert_eq!(found.frames[0].offset, 0, "{pdk}");
            let [upper, lower] = &found.rows[..2] else {
                panic!("the frame of cells' rows first");
            };
            assert_eq!(
                twice_middle(lower, "lower.X4.y"),
                twice_middle(upper, "upper.X3.y"),
                "{pdk}"
            );
        }
        // Rows of two frames, which stand beside each other by their gaps
        // and their alignment.
        let found = beside_lined(
            "sky130A",
            "top",
            &[
                frame("upper", vec![named_row("upper", &["X3"])]),
                frame("lower", vec![named_row("lower", &["X4"])]),
            ],
            &[],
            &[lined("upper", "lower", "out")],
        );
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("a line-up across frames is refused: {found:?}");
        };
        assert_eq!(
            words,
            "cells.stk:9: line_up(contact_set(upper, \"out\"), contact_set(lower, \"out\")): it \
             lines up row 'upper' of frame 'upper' with row 'lower' of frame 'lower', but a \
             line_up places a row of cells within its frame: frames side by side stand beside \
             each other by their gaps and their alignment; place both rows in one frame"
        );
    }

    #[test]
    fn frames_align_at_subcell_axes_and_linked_spanning_trees_and_refuse_invalid() {
        let row_turned = |name: &str, instances: &[&str], angle: Option<i64>| {
            Native::Instances(Instances {
                left: instances.iter().map(|n| n.to_string()).collect(),
                right: None,
                name: Value::from(name),
                mirrored: Vec::new(),
                turned: angle
                    .map(|a| vec![(instances[0].to_string(), a)])
                    .unwrap_or_default(),
                source: Some("cells.stk:4".into()),
            })
        };
        let subcell_map = |names: &[&str]| -> BTreeMap<String, crate::instances::Subcell> {
            let ports: BTreeSet<String> = ["in", "out", "vdd", "vss"]
                .into_iter()
                .map(String::from)
                .collect();
            names
                .iter()
                .map(|n| {
                    (
                        (*n).to_string(),
                        crate::instances::Subcell {
                            ports: ports.clone(),
                            axis: false,
                            paired: false,
                            member: false,
                            interface: None,
                        },
                    )
                })
                .collect()
        };
        let with_subcells =
            |subs: &BTreeMap<String, crate::instances::Subcell>,
             change: fn(&mut BTreeMap<String, cell_rust_proto::ledare::Library>),
             run: &dyn Fn(&Given<'_>) -> Placing<Placement>| {
                given_changed("gf180mcuD", "top", change, |base| {
                    let mut given = *base;
                    given.children.subcells = subs;
                    run(&given)
                })
            };
        let subs = subcell_map(&["X1", "X2"]);

        // 1. Align a single-subcell `cells` row (with off-centre `twice_axis_y = 2800`,
        //    i.e., local y = 1400 nm) with a tap rail, both upright and turned 180 degrees.
        for (angle, expected_twice) in [(None, 2800i64), (Some(180), 2000i64)] {
            let found = with_subcells(
                &subs,
                |libs| {
                    geometry_of(libs, "unit").twice_axis_y = Some(2800);
                },
                &|given| {
                    place_frames(
                        given,
                        &[
                            frame("left", vec![row_turned("stages", &["X1"], angle)]),
                            frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                        ],
                        &[],
                        &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                        &[],
                        None,
                        None,
                        &[],
                        &[],
                    )
                },
            )
            .expect("subcell axis aligns with rail");
            let ground = found.rows.iter().find(|r| r.name == "ground").unwrap();
            let rail = ground.rail.as_ref().unwrap().shape.rect;
            let stages = found.rows.iter().find(|r| r.name == "stages").unwrap();
            let placed_twice = expected_twice + 2 * stages.offset;
            assert_eq!(
                stages.subcell_twice_axis_y,
                Some(placed_twice),
                "angle={angle:?}: Row.subcell_twice_axis_y must record transformed placed axis"
            );
            assert_eq!(
                rail.y0 + rail.y1,
                placed_twice,
                "angle={angle:?}: rail middle must match transformed subcell axis"
            );
        }

        // 2. Linked alignment across a non-monotone 3-frame spanning tree (0 <-- 2 <-- 1):
        //    frame 0 (bias, bottom-aligned with frame 2) and frames 1 & 2 (subcells) aligned at axes.
        let linked = with_subcells(
            &subs,
            |libs| {
                geometry_of(libs, "unit").twice_axis_y = Some(2400);
            },
            &|given| {
                let links = vec![
                    DeclaredAlignLink {
                        frame: 2,
                        anchor: DeclaredAlignAnchor::Bottom,
                        reference: 0,
                        ref_anchor: DeclaredAlignAnchor::Bottom,
                    },
                    DeclaredAlignLink {
                        frame: 1,
                        anchor: DeclaredAlignAnchor::Row("stage_a".into()),
                        reference: 2,
                        ref_anchor: DeclaredAlignAnchor::Row("stage_b".into()),
                    },
                ];
                place_frames_linked(
                    given,
                    &[
                        frame("bias", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                        frame("left", vec![row_turned("stage_a", &["X1"], None)]),
                        frame("right", vec![row_turned("stage_b", &["X2"], None)]),
                    ],
                    &[],
                    &Value::None,
                    &links,
                    &[],
                    None,
                    None,
                    &[],
                    &[],
                )
            },
        )
        .expect("non-monotone spanning tree aligns cleanly");
        assert!(matches!(linked.align, Some(placed::Align::Links(ref ls)) if ls.len() == 2));
        let stage_a = linked.rows.iter().find(|r| r.name == "stage_a").unwrap();
        let stage_b = linked.rows.iter().find(|r| r.name == "stage_b").unwrap();
        assert_eq!(stage_a.offset, stage_b.offset);

        let refusal = |res: Placing<Placement>| match res {
            Err(Failure::Error(Error::Rows(words))) => words,
            other => panic!("expected rows refusal, got {other:?}"),
        };

        // 3. Refusal: quarter-turned subcell lays its horizontal axis across.
        let words = refusal(with_subcells(
            &subs,
            |libs| {
                geometry_of(libs, "unit").twice_axis_y = Some(2400);
            },
            &|given| {
                place_frames(
                    given,
                    &[
                        frame("left", vec![row_turned("stages", &["X1"], Some(90))]),
                        frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                    ],
                    &[],
                    &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                    &[],
                    None,
                    None,
                    &[],
                    &[],
                )
            },
        ));
        assert!(
            words.contains("turns subcell") && words.contains("90"),
            "{words}"
        );

        // 4. Refusal: multi-subcell row of cells cannot be an axis anchor.
        let words = refusal(with_subcells(
            &subs,
            |libs| {
                geometry_of(libs, "unit").twice_axis_y = Some(2400);
            },
            &|given| {
                place_frames(
                    given,
                    &[
                        frame("left", vec![row_turned("stages", &["X1", "X2"], None)]),
                        frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                    ],
                    &[],
                    &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                    &[],
                    None,
                    None,
                    &[],
                    &[],
                )
            },
        ));
        assert!(words.contains("places no subcell alone"), "{words}");

        // 5. Refusal: subcell without recorded `twice_axis_y` forwards `axis_unsettled`.
        let words = refusal(with_subcells(
            &subs,
            |libs| {
                let g = geometry_of(libs, "unit");
                g.twice_axis_y = None;
                g.axis_unsettled = "its sources disagree".to_string();
            },
            &|given| {
                place_frames(
                    given,
                    &[
                        frame("left", vec![row_turned("stages", &["X1"], None)]),
                        frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                    ],
                    &[],
                    &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                    &[],
                    None,
                    None,
                    &[],
                    &[],
                )
            },
        ));
        assert!(
            words.contains("records no horizontal axis") && words.contains("its sources disagree"),
            "{words}"
        );

        // 6. Refusal: non-rail axis parity mismatch (odd grid step `twice_axis_y = 2405` vs rail).
        let words = refusal(with_subcells(
            &subs,
            |libs| {
                geometry_of(libs, "unit").twice_axis_y = Some(2405);
            },
            &|given| {
                place_frames(
                    given,
                    &[
                        frame("left", vec![row_turned("stages", &["X1"], None)]),
                        frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                    ],
                    &[],
                    &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                    &[],
                    None,
                    None,
                    &[],
                    &[],
                )
            },
        ));
        assert!(
            words.contains("can't stand level on the") && words.contains("grid parity"),
            "{words}"
        );

        // 7. Refusal: a hierarchical child block (not a subcell) is not an axis anchor.
        let empty = BTreeMap::new();
        let words = refusal(with_subcells(
            &empty,
            |libs| {
                geometry_of(libs, "unit").twice_axis_y = Some(2400);
            },
            &|given| {
                place_frames(
                    given,
                    &[
                        frame("left", vec![row_turned("stages", &["X1"], None)]),
                        frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                    ],
                    &[],
                    &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                    &[],
                    None,
                    None,
                    &[],
                    &[],
                )
            },
        ));
        assert!(words.contains("places no subcell alone"), "{words}");
    }

    /// The geometry of `libraries`' cell `name`, its Library's first.
    fn geometry_of<'a>(
        libraries: &'a mut BTreeMap<String, cell_rust_proto::ledare::Library>,
        name: &str,
    ) -> &'a mut cell_rust_proto::ledare::Geometry {
        let library = libraries.get_mut(name).expect("its cells");
        let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) =
            library.cells[0].body.as_mut()
        else {
            panic!("{name}'s geometry");
        };
        geometry
    }

    /// An m3 shape of `net` from (x0, y0) to (x1, y1).
    fn m3(net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> cell_rust_proto::ledare::Shape {
        cell_rust_proto::ledare::Shape {
            layer: "m3".to_string(),
            net: net.to_string(),
            rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// A rectangle from (x0, y0) to (x1, y1) of cell.proto's.
    fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> cell_rust_proto::ledare::Rect {
        cell_rust_proto::ledare::Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }
    }

    #[test]
    fn a_meet_of_pins_that_no_metal_backs_is_refused_at_its_source() {
        // The arrays' top pins and the comparator's inputs, their m3
        // columns gone, are pins alone: they touch, but no metal joins
        // them, which the meet's check reads on each of its pins' layers.
        let found = given_changed(
            "gf180mcuD",
            "dac",
            |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                geometry_of(libraries, "half")
                    .shapes
                    .retain(|s| s.net != "top");
                geometry_of(libraries, "latch")
                    .shapes
                    .retain(|s| s.net != "inp" && s.net != "inn");
            },
            |given| {
                super::place(
                    given,
                    &dac_rows(),
                    &[StatedGap::Nm(0)],
                    None,
                    &[],
                    &dac_meets(),
                    &[],
                    &[],
                )
            },
        );
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("{found:?}");
        };
        assert_eq!(
            words,
            "dac.stk:9: meet(contact_set(comparator, \"topp\"), \
             contact_set(left(arrays), \"topp\")): the metal of topp on m3 at the pins of \
             rows comparator and arrays doesn't join where they meet: neither row's cells draw \
             metal of it at the pins there, and pins join only by their metal"
        );
    }

    #[test]
    fn a_meet_whose_pins_metal_joins_merged_on_each_layer_is_placed() {
        // Each array's column holds a rectangle of its own net within its
        // pin that stops 100 nm short of the seam, which the column covers:
        // merged, the metal joins, and the rectangle adds nothing. Taken
        // alone, it would stand under m3's space from the comparator's.
        let placed = given_changed(
            "gf180mcuD",
            "dac",
            |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                geometry_of(libraries, "half")
                    .shapes
                    .push(m3("top", 250, 850, 450, 1100));
            },
            |given| {
                super::place(
                    given,
                    &dac_rows(),
                    &[StatedGap::Nm(0)],
                    None,
                    &[],
                    &dac_meets(),
                    &[],
                    &[],
                )
            },
        );
        assert!(placed.is_ok(), "{placed:?}");
    }

    #[test]
    fn a_meet_whose_pins_metal_doesn_t_join_at_the_seam_is_refused() {
        let opening = "dac.stk:9: meet(contact_set(comparator, \"topp\"), \
                       contact_set(left(arrays), \"topp\")): ";
        let refusal = |change: &dyn Fn(&mut BTreeMap<String, cell_rust_proto::ledare::Library>)| {
            match given_changed("gf180mcuD", "dac", change, |given| {
                super::place(
                    given,
                    &dac_rows(),
                    &[StatedGap::Nm(0)],
                    None,
                    &[],
                    &dac_meets(),
                    &[],
                    &[],
                )
            }) {
                Err(Failure::Error(Error::Rows(words))) => words,
                found => panic!("{found:?}"),
            }
        };
        // Each array's top pin reaches its top edge, but its metal stops
        // 200 nm short of it: the pins touch, their metal doesn't, a gap
        // under m3's space in the net that the meet joins.
        let words = refusal(&|libraries| {
            let half = geometry_of(libraries, "half");
            let column = half
                .shapes
                .iter_mut()
                .find(|s| s.net == "top")
                .expect("the top column");
            column.rect.get_or_insert_default().y1 = 1000;
        });
        let unjoined = format!(
            "{opening}the metal of topp on m3 at the pins of rows comparator and arrays \
             doesn't join where they meet: comparator's at "
        );
        assert!(words.starts_with(&unjoined), "{words}");
        assert!(
            words.contains("stand 200 nm apart, under m3's space of"),
            "{words}"
        );
        // The pins wider, and each array's metal within its pin a column to
        // the seam and a bar across the pin stopping 100 nm short of it,
        // under the comparator's inputs' metal as wide as the pins: the
        // metal joins at the column, but leaves a notch either side of it,
        // 100 nm tall, under m3's space.
        fn widened(libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>) {
            let half = geometry_of(libraries, "half");
            half.shapes.push(m3("top", 100, 900, 600, 1100));
            let pin = half
                .pins
                .iter_mut()
                .find(|p| p.net == "top")
                .expect("its pin");
            *pin.rect.get_or_insert_default() = rect(100, 800, 600, 1200);
            let latch = geometry_of(libraries, "latch");
            latch.shapes.push(m3("inp", -800, 0, -300, 400));
            latch.shapes.push(m3("inn", 300, 0, 800, 400));
            for (net, x0, x1) in [("inp", -800, -300), ("inn", 300, 800)] {
                let pin = latch
                    .pins
                    .iter_mut()
                    .find(|p| p.net == net)
                    .expect("its pin");
                *pin.rect.get_or_insert_default() = rect(x0, 0, x1, 400);
            }
        }
        let words = refusal(&widened);
        assert!(words.starts_with(&unjoined), "{words}");
        assert!(
            words.contains("stand 100 nm apart, under m3's space of"),
            "{words}"
        );
        // The same with the bar reaching the seam: one piece, which joins.
        let placed = given_changed(
            "gf180mcuD",
            "dac",
            |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                widened(libraries);
                let half = geometry_of(libraries, "half");
                let bar = half.shapes.last_mut().expect("the bar");
                bar.rect.get_or_insert_default().y1 = 1200;
            },
            |given| {
                super::place(
                    given,
                    &dac_rows(),
                    &[StatedGap::Nm(0)],
                    None,
                    &[],
                    &dac_meets(),
                    &[],
                    &[],
                )
            },
        );
        assert!(placed.is_ok(), "{placed:?}");
        // A bar on each array's top stem, within its pin but past it either
        // side, stopping 200 nm short of the seam, under the comparator's
        // inputs' wider metal: the bar is of the pin's conductor, which the
        // meet joins, and the meet's own check finds the notch between it
        // and the comparator's metal, 200 nm under m3's space.
        let words = refusal(&|libraries| {
            geometry_of(libraries, "half")
                .shapes
                .push(m3("top", 0, 900, 700, 1000));
            let latch = geometry_of(libraries, "latch");
            latch.shapes.push(m3("inp", -900, 0, -200, 300));
            latch.shapes.push(m3("inn", 200, 0, 900, 300));
        });
        assert!(words.starts_with(&unjoined), "{words}");
        assert!(
            words.contains("stand 200 nm apart, under m3's space of"),
            "{words}"
        );
    }

    #[test]
    fn a_meet_whose_metal_joins_in_a_neck_is_refused() {
        // gf180mcuD: each input of the comparator an m3 bar 1 um long away
        // from the axis, each array's top an m3 bar 1 um long towards it,
        // their pins the 100 nm where the bars' ends stand one over the
        // other. Each pin is backed by its bar, the pins touch and the
        // bars meet edge to edge with no notch, but over 100 nm: the joined
        // metal crosses the seam in a neck under M3.1's least width, 280 nm.
        let bar = |net: &str, r: cell_rust_proto::ledare::Rect| cell_rust_proto::ledare::Shape {
            layer: "m3".to_string(),
            net: net.to_string(),
            rect: buffa::MessageField::some(r),
            ..Default::default()
        };
        let pin = |net: &str, r: cell_rust_proto::ledare::Rect| cell_rust_proto::ledare::Pin {
            layer: "m3".to_string(),
            net: net.to_string(),
            rect: buffa::MessageField::some(r),
            ..Default::default()
        };
        let found = given_changed(
            "gf180mcuD",
            "dac",
            |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                let latch = geometry_of(libraries, "latch");
                latch.shapes.retain(|s| s.layer != "m3");
                latch.pins.retain(|p| p.layer != "m3");
                for (net, metal, at) in [
                    (
                        "inp",
                        rect(-2450, 0, -1450, 400),
                        rect(-1550, 0, -1450, 400),
                    ),
                    ("inn", rect(1450, 0, 2450, 400), rect(1450, 0, 1550, 400)),
                ] {
                    latch.shapes.push(bar(net, metal));
                    latch.pins.push(pin(net, at));
                }
                let half = geometry_of(libraries, "half");
                half.shapes.retain(|s| s.layer != "m3");
                half.pins.retain(|p| p.layer != "m3");
                half.shapes.push(bar("top", rect(200, 800, 1200, 1200)));
                half.pins.push(pin("top", rect(1100, 800, 1200, 1200)));
            },
            |given| {
                super::place(
                    given,
                    &dac_rows(),
                    &[StatedGap::Nm(0)],
                    None,
                    &[],
                    &dac_meets(),
                    &[],
                    &[],
                )
            },
        );
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("a neck is refused: {found:?}");
        };
        assert!(
            words.starts_with(
                "dac.stk:9: meet(contact_set(comparator, \"topp\"), contact_set(left(arrays), \
                 \"topp\")): the metal of topp on m3 at the pins of rows comparator and arrays \
                 doesn't join where they meet: comparator's and arrays's meet only from"
            ),
            "{words}"
        );
        assert!(
            words.ends_with("100 nm, under m3's least width of 280 nm, a neck of the joined metal"),
            "{words}"
        );
    }

    #[test]
    fn a_meet_joins_the_metal_merged_with_its_pins_as_theirs() {
        // gf180mcuD: each array's top column with two strips of its net
        // 15 nm wide beside it, outside its pin, from the rail up to its top
        // edge, as the cell's own lowering widens a long line under G13
        // (the CDAC's top-plate column, 280 nm to 310). The strips are of
        // the pin's conductor, merged with its column, so the meet joins
        // them with the comparator's input as its pin's metal: the rows
        // stand edge to edge, the pins touching. Held as other metal, the
        // strips would keep m3's relaxed 310 nm from the comparator's pin of
        // their net, which faces them, and the rows would stand that far
        // apart, the pins not touching.
        let found = given_changed(
            "gf180mcuD",
            "dac",
            |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                let half = geometry_of(libraries, "half");
                half.shapes.push(m3("top", 185, 300, 200, 1200));
                half.shapes.push(m3("top", 500, 300, 515, 1200));
            },
            |given| {
                super::place(
                    given,
                    &dac_rows(),
                    &[StatedGap::Nm(0)],
                    None,
                    &[],
                    &dac_meets(),
                    &[],
                    &[],
                )
            },
        )
        .expect("placed");
        let [comparator, arrays] = found.rows.as_slice() else {
            panic!("two rows");
        };
        assert_eq!(arrays.envelope.y1, comparator.envelope.y0);
    }
}

mod rows_of_a_diode {
    //! A row of a diode among the rows (`diode_row`): the diode as
    //! `passives::diode` draws it, its diffusion's middle on the axis, its
    //! tap's rail the row's rail, on the terminal that the tap ties, its
    //! other terminal a contact that holds a via's pad, drawn once, and the
    //! refusals of a row of no diode of the schematic.

    use super::*;
    use crate::declarations::Transistors;
    use crate::fixtures::{descriptor, inverter};

    fn diodes(names: &[&str]) -> Native {
        Native::Diodes(Diodes {
            names: names.iter().map(|n| n.to_string()).collect(),
            name: Value::from("guard"),
            source: Some("diodes.stk:4".into()),
        })
    }

    /// The schematic's diodes: D1, an N+ diode 1 um square from vss, the
    /// substrate, to g, and D2, a P+ diode 1 um square from g to w, the
    /// n-well, of `pdk`'s classes.
    fn schematic(pdk: &Pdk) -> BTreeMap<String, Diode> {
        let cell = |junction: diode_class::Junction| {
            pdk.diode_classes
                .iter()
                .find(|c| c.junction.as_known() == Some(junction))
                .map(|c| c.cell.clone())
                .expect("a class of the junction")
        };
        [
            (
                "D1",
                Diode {
                    a: "vss".into(),
                    c: "g".into(),
                    cell: cell(diode_class::Junction::N_IN_SUBSTRATE),
                    width: 1000,
                    length: 1000,
                },
            ),
            (
                "D2",
                Diode {
                    a: "g".into(),
                    c: "w".into(),
                    cell: cell(diode_class::Junction::P_IN_NWELL),
                    width: 1000,
                    length: 1000,
                },
            ),
        ]
        .into_iter()
        .map(|(n, d)| (n.to_string(), d))
        .collect()
    }

    /// `rows` placed on `pdk` as one frame, with the schematic's diodes and
    /// an inverter's MOSFETs.
    fn placed(pdk: &str, rows: &[Native]) -> Placing<Placement> {
        let tech = tech(pdk);
        let found = descriptor(pdk);
        let devices = inverter(&found, 1);
        let diodes = schematic(&found);
        let given = Given {
            tech: &tech,
            least: LeastRows::default(),
            devices: &devices,
            grounds: &["vss".to_string()].into(),
            resistors: &BTreeMap::new(),
            capacitors: &BTreeMap::new(),
            diodes: &diodes,
            children: Children {
                instances: &BTreeMap::new(),
                cells: &BTreeMap::new(),
                differing: &BTreeSet::new(),
                modules: &BTreeMap::new(),
                subcells: &BTreeMap::new(),
                child_interfaces: None,
            },
            matched: &BTreeSet::new(),
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &BTreeMap::new(),
            uncontacted: &crate::uncontacted::Circuit::default(),
            script: false,
            rows: (0xd10de, rows.len() as u64),
            fill_groups: &[],
            units: &BTreeMap::new(),
        };
        super::place(&given, rows, &[], None, &[], &[], &[], &[])
    }

    use pdk_rust_proto::ledare::{Pdk, diode_class};

    #[test]
    fn a_row_of_a_diode_is_its_drawing_centred_its_tap_s_rail_the_row_s() {
        for pdk in ["gf180mcuD", "sky130A"] {
            let tech = tech(pdk);
            for (device, inner, outer, body) in [("D1", "c", "a", "vss"), ("D2", "a", "c", "w")] {
                let found = placed(pdk, &[diodes(&[device])]).expect("placed");
                let [row] = found.rows.as_slice() else {
                    panic!("one row: {:?}", found.rows);
                };
                // Drawn as `passives::diode` draws it, moved across alone.
                let diode = &schematic(&descriptor(pdk))[device];
                let drawn =
                    passives::diode(&tech, LeastRows::default(), device, diode).expect("drawn");
                assert_eq!(found.shapes.len(), drawn.shapes.len(), "{pdk} {device}");
                let diffusion = found
                    .shapes
                    .iter()
                    .find(|s| s.layer == "diff")
                    .expect("its diffusion")
                    .rect;
                assert!(
                    (diffusion.x0 + diffusion.x1).abs() <= tech.grid(),
                    "{pdk} {device}: {diffusion:?} isn't centred"
                );
                // Its tap's rail is the row's, on the terminal that the tap
                // ties, and its other terminal its one contact.
                let rail = row.rail.as_ref().expect("a rail");
                assert_eq!(rail.name, "guard.rail");
                assert_eq!(rail.kind, "rail");
                assert_eq!(rail.shape.net, body, "{pdk} {device}");
                let drawn_rail = drawn
                    .terminals
                    .iter()
                    .find(|t| t.name == outer)
                    .expect("the tap's terminal");
                assert_eq!(rail.shape.rect.height(), drawn_rail.shape.rect.height());
                let names: Vec<&str> = row.contacts.iter().map(|c| c.name.as_str()).collect();
                assert_eq!(names, [format!("guard.{device}.{inner}")], "{pdk}");
                let contact = &row.contacts[0];
                assert_eq!(contact.kind, "terminal");
                let net = if inner == "a" { &diode.a } else { &diode.c };
                assert_eq!(&contact.shape.net, net, "{pdk} {device}");
                // Its terminal holds a via's pad either way.
                let via = &tech.pdk().layout.cuts[tech.cut_between("m1", "m2").expect("via1")];
                let pad = via.size_nm + 2 * tech.enclosure("m1", &via.name).expect("m1's").ends;
                let r = contact.shape.rect;
                assert!(
                    r.width() >= pad && r.height() >= pad,
                    "{pdk} {device}: {r:?}"
                );
                assert!(contact.shape.rect.y0 > rail.shape.rect.y1);
                assert_eq!(found.diodes.entries, [(device.to_string(), 1)]);
                assert!(found.strips.entries.is_empty() && found.plates.entries.is_empty());
                assert_eq!(row.clearance, drawn.clearance);
            }
        }
    }

    #[test]
    fn a_row_of_a_diode_stacks_among_rows_of_transistors_and_their_taps() {
        // An inverter's rows above and below the diode, which ends the PMOS
        // row's well: each row stacks clear of the diode's drawing.
        let mos = |name: &str, device: &str, sd: &str| {
            Native::Cell(CellRow::Transistors(Transistors {
                name: name.to_string(),
                left: vec![device.to_string()],
                right: None,
                marks: Vec::new(),
                sd: Value::from(sd),
                dummies: Value::Int(0),
                butted: Value::Bool(false),
                source: None,
            }))
        };
        let tap = |name: &str, net: &str| {
            Native::Cell(CellRow::Taps(Taps {
                name: name.to_string(),
                ..Taps::on(net)
            }))
        };
        for pdk in ["gf180mcuD", "sky130A"] {
            let rows = [
                tap("top", "vdd"),
                mos("pmos", "MP", "down"),
                diodes(&["D1"]),
                mos("nmos", "MN", "up"),
                tap("bottom", "vss"),
            ];
            let found = placed(pdk, &rows).expect("placed");
            let row = |name: &str| found.rows.iter().find(|r| r.name == name).expect(name);
            let guard = row("guard");
            for other in ["pmos", "nmos"] {
                let r = row(other);
                assert!(
                    r.envelope.y1 + guard.clearance <= guard.envelope.y0
                        || guard.envelope.y1 + guard.clearance <= r.envelope.y0,
                    "{pdk}: {other} {:?} stands within the diode's clearance of {:?}",
                    r.envelope,
                    guard.envelope
                );
            }
        }
    }

    #[test]
    fn a_row_of_no_diode_of_the_schematic_is_refused_after_its_source() {
        let found = placed("sky130A", &[diodes(&["MN"])]);
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("{found:?}");
        };
        assert_eq!(
            words,
            "diodes.stk:4: diodes('MN', name='guard'): MN is no diode of the schematic"
        );
        let again = Native::Diodes(Diodes {
            names: vec!["D1".into()],
            name: Value::from("again"),
            source: None,
        });
        let found = placed("sky130A", &[diodes(&["D1"]), again]);
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("{found:?}");
        };
        assert!(words.contains("draws D1 in two passive rows"), "{words}");
    }
}

#[test]
fn a_rows_own_nets_are_its_taps_and_its_devices_terminals_sorted() {
    // Of the rows as `own_nets` reads its declarations, and as the
    // techniques' checks give them: a row of taps' net, each of a row's
    // devices' terminals and bulk, sorted and each once, and nothing of a
    // device that the schematic doesn't hold.
    let mosfet = |d: &str, g: &str, s: &str, b: &str| Mosfet {
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: b.to_string(),
        ..Default::default()
    };
    let devices: Devices = [
        ("M1".to_string(), mosfet("o", "i", "t", "vss")),
        ("M2".to_string(), mosfet("t", "b", "vss", "vss")),
    ]
    .into();
    let rows = [
        Own::Taps("vdd"),
        Own::Transistors(vec!["M2", "MX", "M1"]),
        Own::Taps("vdd"),
    ];
    let found = own_nets_of(rows.clone(), |name| devices.get(name));
    let expected: Vec<&str> = vec!["b", "i", "o", "t", "vdd", "vss"];
    assert_eq!(
        found.iter().map(String::as_str).collect::<Vec<_>>(),
        expected
    );
    // And `own_nets` of the declarations reads them so.
    let taps = CellRow::Taps(Taps::on("vdd"));
    let transistors = CellRow::Transistors(crate::declarations::Transistors {
        name: String::new(),
        left: vec!["M2".to_string(), "MX".to_string()],
        right: Some(vec!["M1".to_string()]),
        marks: Vec::new(),
        sd: Value::None,
        dummies: Value::None,
        butted: Value::None,
        source: None,
    });
    assert_eq!(own_nets(&[&taps, &transistors], &devices), found);
    assert!(own_nets_of([], |name| devices.get(name)).is_empty());
}

/// The cases that mirrored_test.py held the rows' copies of Python's
/// methods to while their Python lived, `NativeContact.obstacle`,
/// `TapDistance.moved` and `.describe`, `NativeRing.moved`, the names of
/// `Transistors`, `Resistors`, `Instances` and `CapacitorUnits`, and
/// `Taps(net, source=None)` (proposals/cpython_shaped_helpers.md, step 5),
/// each made as the Python's generators made it, its whole answer held to
/// an oracle that states what the Python did. A few dozen of the Python's
/// own answers, recorded at a150faf0e by
/// ledare/layout/record_mirrored_cases.py, are held as anchors, each case
/// written as the record writes it; every oracle agreed with the whole
/// record, 2,153 cases, once, before it went. `TapDistance.describe`
/// keeps all 60 of its recorded answers, as its oracle: they are Python's
/// formats "g" and ".3f" of a float, which no oracle short of
/// `python_format`, the crate that the Rust writes them with, restates.
mod mirrored_cases {
    use crate::declarations::{CapacitorUnits, Instances, Resistors, Taps, Transistors};
    use crate::native::{Contact, Ring, TapDistance};
    use crate::text::Value;
    use devices::{Rect, Shape};
    use ledare_literals::{float, quoted};
    use std::collections::HashMap;

    /// Recorded cases: each copy's path, a case's inputs and the Python's
    /// answer, as the record wrote them.
    const ANCHORS: &[(&str, &str, &str)] = &[
        // rows::native::Contact::obstacle: 11 of 11.
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('a'),)"#,
            r#"'native.a'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('pair.vss.sd.0'),)"#,
            r#"'native.pair.vss.sd.0'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('µ'),)"#,
            r#"'native.µ'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact(''),)"#,
            r#"'native.'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('row.rail'),)"#,
            r#"'native.row.rail'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('native.x'),)"#,
            r#"'native.native.x'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('a.b.c'),)"#,
            r#"'native.a.b.c'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact(' '),)"#,
            r#"'native. '"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('M1.d.sd.12'),)"#,
            r#"'native.M1.d.sd.12'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('loads.R1.a'),)"#,
            r#"'native.loads.R1.a'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'),)"#,
            r#"'native.xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'"#,
        ),
        // rows::native::TapDistance::moved: 29 of 240.
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)), 0, 0)"#,
            r#"(0.0, 0.0, 0.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)), 5, -7)"#,
            r#"(0.0, 5.0, -7.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(0.0, 9007199254740992.0, -9007199254740992.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)), -1000, 3)"#,
            r#"(0.0, -1000.0, 3.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 15000, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(0.0, 9007199254740992.0, -9007199254740992.0, 5.0, 15000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 20001, ('t',)), -1000, 3)"#,
            r#"(0.0, -1000.0, 3.0, 5.0, 20001, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 15000, ('below', 'above')), 5, -7)"#,
            r#"(0.0, 5.0, -7.0, 5.0, 15000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 20001, ('below', 'above')), 9007199254740993, -9007199254740993)"#,
            r#"(0.0, 9007199254740992.0, -9007199254740992.0, 5.0, 20001, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 15000, ('t',)), 0, 0)"#,
            r#"(3000.125, 1.5, -2.25, 5.0, 15000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 20001, ('t',)), 5, -7)"#,
            r#"(3000.125, 6.5, -9.25, 5.0, 20001, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 6000, ('below', 'above')), -1000, 3)"#,
            r#"(3000.125, -998.5, 0.75, 5.0, 6000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 20001, ('below', 'above')), 0, 0)"#,
            r#"(3000.125, 1.5, -2.25, 5.0, 20001, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 6000, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(10000000000.0, 1.0007199254740992e+16, -1.0007199254740992e+16, 0.0, 6000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 20001, ('t',)), 0, 0)"#,
            r#"(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 20001, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 6000, ('below', 'above')), 5, -7)"#,
            r#"(10000000000.0, 1000000000000005.0, -1000000000000007.0, 0.0, 6000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 123456, ('below', 'above')), -1000, 3)"#,
            r#"(10000000000.0, 999999999999000.0, -999999999999997.0, 0.0, 123456, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 6000, ('t',)), 0, 0)"#,
            r#"(0.3, 0.1, 0.2, 0.125, 6000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 123456, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(0.3, 9007199254740992.0, -9007199254740992.0, 0.125, 123456, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 0, ('below', 'above')), -1000, 3)"#,
            r#"(0.3, -999.9, 3.2, 0.125, 0, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 123456, ('below', 'above')), 5, -7)"#,
            r#"(0.3, 5.1, -6.8, 0.125, 123456, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 0, ('t',)), -1000, 3)"#,
            r#"(12345.678901, -7789.123456, 98768.4321, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 123456, ('t',)), 0, 0)"#,
            r#"(12345.678901, -6789.123456, 98765.4321, 5.0, 123456, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 0, ('below', 'above')), 9007199254740993, -9007199254740993)"#,
            r#"(12345.678901, 9007199254734203.0, -9007199254642227.0, 5.0, 0, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 15000, ('below', 'above')), -1000, 3)"#,
            r#"(12345.678901, -7789.123456, 98768.4321, 5.0, 15000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 0, ('t',)), 5, -7)"#,
            r#"(inf, 5.0, -7.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 15000, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(inf, 9007199254740992.0, -9007199254740992.0, 5.0, 15000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 0, ('below', 'above')), 0, 0)"#,
            r#"(inf, 0.0, 0.0, 5.0, 0, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 15000, ('below', 'above')), 5, -7)"#,
            r#"(inf, 5.0, -7.0, 5.0, 15000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 20001, ('below', 'above')), -1000, 3)"#,
            r#"(inf, -1000.0, 3.0, 5.0, 20001, ['below', 'above'])"#,
        ),
        // rows::native::TapDistance::describe: 60 of 60.
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 6000, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 15000, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 123456, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 20001, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 0, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 6000, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 15000, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 123456, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 20001, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 0, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 6000, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 15000, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 123456, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 20001, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 0, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 6000, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 15000, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 123456, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 20001, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 0, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 6000, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 15000, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 123456, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 20001, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 0, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 6000, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 15000, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 123456, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 20001, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 0, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 6000, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 15000, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 123456, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 20001, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        // rows::native::Ring::moved: 29 of 558.
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 1), Rect(0, 0, 1, 1))), 0, 0)"#,
            r#"(((0, 0, 1, 1), (0, 0, 1, 1)), [('m1', (0, 0, 1, 1), 'vss'), ('tap', (0, 0, 1, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 1), Rect(0, 0, 1, 1))), 3, -2)"#,
            r#"(((3, -2, 4, -1), (3, -2, 4, -1)), [('m1', (3, -2, 4, -1), 'vss'), ('tap', (3, -2, 4, -1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 1), Rect(0, 0, 1, 1))), -5, 7)"#,
            r#"(((-5, 7, -4, 8), (-5, 7, -4, 8)), [('m1', (-5, 7, -4, 8), 'vss'), ('tap', (-5, 7, -4, 8), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 2), Rect(0, 0, 3, 2))), 0, 0)"#,
            r#"(((0, 0, 1, 2), (0, 0, 3, 2)), [('m1', (0, 0, 1, 2), 'vss'), ('tap', (0, 0, 3, 2), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 3), Rect(1, 0, 3, 3))), 3, -2)"#,
            r#"(((3, -2, 4, 1), (4, -2, 6, 1)), [('m1', (3, -2, 4, 1), 'vss'), ('tap', (4, -2, 6, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 1, 1, 3), Rect(0, 1, 1, 2))), 3, -2)"#,
            r#"(((3, -1, 4, 1), (3, -1, 4, 0)), [('m1', (3, -1, 4, 1), 'vss'), ('tap', (3, -1, 4, 0), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 2, 1, 3), Rect(0, 1, 3, 3))), -5, 7)"#,
            r#"(((-5, 9, -4, 10), (-5, 8, -2, 10)), [('m1', (-5, 9, -4, 10), 'vss'), ('tap', (-5, 8, -2, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 2, 1), Rect(1, 2, 3, 3))), -5, 7)"#,
            r#"(((-5, 7, -3, 8), (-4, 9, -2, 10)), [('m1', (-5, 7, -3, 8), 'vss'), ('tap', (-4, 9, -2, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 2, 3), Rect(0, 0, 3, 2))), 0, 0)"#,
            r#"(((0, 0, 2, 3), (0, 0, 3, 2)), [('m1', (0, 0, 2, 3), 'vss'), ('tap', (0, 0, 3, 2), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 1, 2, 2), Rect(1, 0, 3, 3))), 0, 0)"#,
            r#"(((0, 1, 2, 2), (1, 0, 3, 3)), [('m1', (0, 1, 2, 2), 'vss'), ('tap', (1, 0, 3, 3), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 2, 2, 3), Rect(0, 1, 1, 2))), 0, 0)"#,
            r#"(((0, 2, 2, 3), (0, 1, 1, 2)), [('m1', (0, 2, 2, 3), 'vss'), ('tap', (0, 1, 1, 2), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 3, 1), Rect(0, 1, 3, 3))), 3, -2)"#,
            r#"(((3, -2, 6, -1), (3, -1, 6, 1)), [('m1', (3, -2, 6, -1), 'vss'), ('tap', (3, -1, 6, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 3, 2), Rect(1, 2, 3, 3))), 3, -2)"#,
            r#"(((3, -2, 6, 0), (4, 0, 6, 1)), [('m1', (3, -2, 6, 0), 'vss'), ('tap', (4, 0, 6, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 1, 3, 2), Rect(0, 0, 2, 1))), -5, 7)"#,
            r#"(((-5, 8, -2, 9), (-5, 7, -3, 8)), [('m1', (-5, 8, -2, 9), 'vss'), ('tap', (-5, 7, -3, 8), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 1, 3, 3), Rect(1, 0, 2, 2))), -5, 7)"#,
            r#"(((-5, 8, -2, 10), (-4, 7, -3, 9)), [('m1', (-5, 8, -2, 10), 'vss'), ('tap', (-4, 7, -3, 9), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 2, 3, 3), Rect(2, 0, 3, 3))), -5, 7)"#,
            r#"(((-5, 9, -2, 10), (-3, 7, -2, 10)), [('m1', (-5, 9, -2, 10), 'vss'), ('tap', (-3, 7, -2, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 0, 2, 2), Rect(0, 1, 3, 3))), 0, 0)"#,
            r#"(((1, 0, 2, 2), (0, 1, 3, 3)), [('m1', (1, 0, 2, 2), 'vss'), ('tap', (0, 1, 3, 3), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 0, 2, 3), Rect(1, 2, 3, 3))), 0, 0)"#,
            r#"(((1, 0, 2, 3), (1, 2, 3, 3)), [('m1', (1, 0, 2, 3), 'vss'), ('tap', (1, 2, 3, 3), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 1, 2, 3), Rect(0, 0, 2, 1))), 3, -2)"#,
            r#"(((4, -1, 5, 1), (3, -2, 5, -1)), [('m1', (4, -1, 5, 1), 'vss'), ('tap', (3, -2, 5, -1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 2, 2, 3), Rect(1, 0, 2, 2))), 3, -2)"#,
            r#"(((4, 0, 5, 1), (4, -2, 5, 0)), [('m1', (4, 0, 5, 1), 'vss'), ('tap', (4, -2, 5, 0), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 0, 3, 1), Rect(2, 0, 3, 3))), -5, 7)"#,
            r#"(((-4, 7, -2, 8), (-3, 7, -2, 10)), [('m1', (-4, 7, -2, 8), 'vss'), ('tap', (-3, 7, -2, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 0, 3, 3), Rect(0, 1, 2, 2))), -5, 7)"#,
            r#"(((-4, 7, -2, 10), (-5, 8, -3, 9)), [('m1', (-4, 7, -2, 10), 'vss'), ('tap', (-5, 8, -3, 9), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 1, 3, 2), Rect(1, 1, 2, 3))), -5, 7)"#,
            r#"(((-4, 8, -2, 9), (-4, 8, -3, 10)), [('m1', (-4, 8, -2, 9), 'vss'), ('tap', (-4, 8, -3, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 2, 3, 3), Rect(0, 0, 2, 1))), 0, 0)"#,
            r#"(((1, 2, 3, 3), (0, 0, 2, 1)), [('m1', (1, 2, 3, 3), 'vss'), ('tap', (0, 0, 2, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 0, 3, 1), Rect(1, 0, 2, 2))), 0, 0)"#,
            r#"(((2, 0, 3, 1), (1, 0, 2, 2)), [('m1', (2, 0, 3, 1), 'vss'), ('tap', (1, 0, 2, 2), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 0, 3, 2), Rect(2, 0, 3, 3))), 3, -2)"#,
            r#"(((5, -2, 6, 0), (5, -2, 6, 1)), [('m1', (5, -2, 6, 0), 'vss'), ('tap', (5, -2, 6, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 1, 3, 2), Rect(0, 1, 2, 2))), 3, -2)"#,
            r#"(((5, -1, 6, 0), (3, -1, 5, 0)), [('m1', (5, -1, 6, 0), 'vss'), ('tap', (3, -1, 5, 0), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 1, 3, 3), Rect(1, 1, 2, 3))), -5, 7)"#,
            r#"(((-3, 8, -2, 10), (-4, 8, -3, 10)), [('m1', (-3, 8, -2, 10), 'vss'), ('tap', (-4, 8, -3, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 2, 3, 3), Rect(2, 2, 3, 3))), -5, 7)"#,
            r#"(((-3, 9, -2, 10), (-3, 9, -2, 10)), [('m1', (-3, 9, -2, 10), 'vss'), ('tap', (-3, 9, -2, 10), 'vss')])"#,
        ),
        // rows::declarations::Transistors::names: 29 of 340.
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors((), None),)"#,
            r#"[]"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors((), ()),)"#,
            r#"[]"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors((), ()),)"#,
            r#"[]"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors((), ('M9',)),)"#,
            r#"['M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ',), ('µ',)),)"#,
            r#"['µ', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'M2'), ('M9',)),)"#,
            r#"['M1', 'M2', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'M2'), ()),)"#,
            r#"['M2', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'M1'), ('M1', 'µ')),)"#,
            r#"['µ', 'M1', 'M1', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'M1'), None),)"#,
            r#"['a b', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'a b'), ()),)"#,
            r#"['a b', 'a b']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'M1', 'µ'), ('M9',)),)"#,
            r#"['M1', 'M1', 'µ', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'M2', 'µ'), None),)"#,
            r#"['M1', 'M2', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'µ', 'M2'), ('M2', 'µ', 'M1')),)"#,
            r#"['M1', 'µ', 'M2', 'M2', 'µ', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'a b', 'M2'), None),)"#,
            r#"['M1', 'a b', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'M1', 'M1'), ()),)"#,
            r#"['M2', 'M1', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'M1', 'a b'), ('M9',)),)"#,
            r#"['M2', 'M1', 'a b', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'M2', 'a b'), None),)"#,
            r#"['M2', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'µ', 'µ'), ('µ', 'µ', 'M2')),)"#,
            r#"['M2', 'µ', 'µ', 'µ', 'µ', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'a b', 'M2'), ('M9',)),)"#,
            r#"['M2', 'a b', 'M2', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'M1', 'M2'), ()),)"#,
            r#"['µ', 'M1', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'M2', 'M1'), ('M9',)),)"#,
            r#"['µ', 'M2', 'M1', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'µ', 'M1'), None),)"#,
            r#"['µ', 'µ', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'µ', 'a b'), ('a b', 'µ', 'µ')),)"#,
            r#"['µ', 'µ', 'a b', 'a b', 'µ', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'a b', 'µ'), ('M9',)),)"#,
            r#"['µ', 'a b', 'µ', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'M1', 'µ'), ()),)"#,
            r#"['a b', 'M1', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'M2', 'M2'), ('M2', 'M2', 'a b')),)"#,
            r#"['a b', 'M2', 'M2', 'M2', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'µ', 'M2'), None),)"#,
            r#"['a b', 'µ', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'a b', 'M1'), ()),)"#,
            r#"['a b', 'a b', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'a b', 'a b'), ('M9',)),)"#,
            r#"['a b', 'a b', 'a b', 'M9']"#,
        ),
        // rows::declarations::Resistors::names: 29 of 312.
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1',), None, ()),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1',), ('M1\'',), ('M1',)),)"#,
            r#"['M1', 'M1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2',), None, ()),)"#,
            r#"['M2']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2',), ('M2\'',), ('M2',)),)"#,
            r#"['M2', 'M2\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1', 'M2'), None, ()),)"#,
            r#"['M1', 'M2']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', 'µ'), ('M2\'', 'µ\''), ('M2',)),)"#,
            r#"['M2', 'µ', 'M2\'', 'µ\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('µ', 'a b'), ('µ\'', 'a b\''), ('µ',)),)"#,
            r#"['µ', 'a b', 'µ\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('a b', 'M\'1'), None, ()),)"#,
            r#"['a b', 'M\'1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', 'M1'), None, ()),)"#,
            r#"['M\'1', 'M1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1', 'M2', 'a b'), ('M1\'', 'M2\'', 'a b\''), ('M1',)),)"#,
            r#"['M1', 'M2', 'a b', 'M1\'', 'M2\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1', 'µ', 'M\'1'), ('M1\'', 'µ\'', 'M\'1\''), ('M1',)),)"#,
            r#"['M1', 'µ', 'M\'1', 'M1\'', 'µ\'', 'M\'1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1', '', 'a b'), None, ()),)"#,
            r#"['M1', '', 'a b']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', 'M1', 'µ'), None, ()),)"#,
            r#"['M2', 'M1', 'µ']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', 'µ', ''), None, ()),)"#,
            r#"['M2', 'µ', '']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', '', 'M1'), ('M2\'', '\'', 'M1\''), ('M2',)),)"#,
            r#"['M2', '', 'M1', 'M2\'', '\'', 'M1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', 'M\'1', 'a b'), ('M2\'', 'M\'1\'', 'a b\''), ('M2',)),)"#,
            r#"['M2', 'M\'1', 'a b', 'M2\'', 'M\'1\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('µ', 'M2', 'a b'), None, ()),)"#,
            r#"['µ', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('µ', 'a b', 'M\'1'), None, ()),)"#,
            r#"['µ', 'a b', 'M\'1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('µ', 'M\'1', 'M2'), ('µ\'', 'M\'1\'', 'M2\''), ('µ',)),)"#,
            r#"['µ', 'M\'1', 'M2', 'µ\'', 'M\'1\'', 'M2\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('a b', 'M1', 'M\'1'), ('a b\'', 'M1\'', 'M\'1\''), ('a b',)),)"#,
            r#"['a b', 'M1', 'M\'1', 'a b\'', 'M1\'', 'M\'1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('a b', 'µ', 'M2'), ('a b\'', 'µ\'', 'M2\''), ('a b',)),)"#,
            r#"['a b', 'µ', 'M2', 'a b\'', 'µ\'', 'M2\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('a b', 'M\'1', 'M1'), None, ()),)"#,
            r#"['a b', 'M\'1', 'M1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('', 'M1', 'a b'), None, ()),)"#,
            r#"['', 'M1', 'a b']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('', 'µ', 'M1'), ('\'', 'µ\'', 'M1\''), ('',)),)"#,
            r#"['', 'µ', 'M1', '\'', 'µ\'', 'M1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('', 'a b', 'µ'), ('\'', 'a b\'', 'µ\''), ('',)),)"#,
            r#"['', 'a b', 'µ', '\'', 'a b\'', 'µ\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', 'M1', 'µ'), None, ()),)"#,
            r#"['M\'1', 'M1', 'µ']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', 'M2', ''), None, ()),)"#,
            r#"['M\'1', 'M2', '']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', 'a b', 'M2'), ('M\'1\'', 'a b\'', 'M2\''), ('M\'1',)),)"#,
            r#"['M\'1', 'a b', 'M2', 'M\'1\'', 'a b\'', 'M2\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', '', 'a b'), ('M\'1\'', '\'', 'a b\''), ('M\'1',)),)"#,
            r#"['M\'1', '', 'a b', 'M\'1\'', '\'', 'a b\'']"#,
        ),
        // rows::declarations::Instances::names: 29 of 468.
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1',), None, (), ()),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1',), ('M1\'',), ('M1',), ()),)"#,
            r#"['M1', 'M1\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1',), None, (), (('M1', 90),)),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2',), None, (), ()),)"#,
            r#"['M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2',), ('M2\'',), ('M2',), ()),)"#,
            r#"['M2', 'M2\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2',), None, (), (('M2', 90),)),)"#,
            r#"['M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1', 'M2'), None, (), (('M2', 90),)),)"#,
            r#"['M1', 'M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2', 'a b'), None, (), (('a b', 90),)),)"#,
            r#"['M2', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('µ', 'M\'1'), ('µ\'', 'M\'1\''), ('µ',), ()),)"#,
            r#"['µ', 'M\'1', 'µ\'', 'M\'1\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('', 'M2'), None, (), ()),)"#,
            r#"['', 'M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M\'1', 'a b'), None, (), ()),)"#,
            r#"['M\'1', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1', 'µ', 'M2'), None, (), (('M2', 90),)),)"#,
            r#"['M1', 'µ', 'M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1', 'a b', 'M\'1'), ('M1\'', 'a b\'', 'M\'1\''), ('M1',), ()),)"#,
            r#"['M1', 'a b', 'M\'1', 'M1\'', 'a b\'', 'M\'1\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1', 'M\'1', 'a b'), None, (), ()),)"#,
            r#"['M1', 'M\'1', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2', 'µ', 'a b'), None, (), ()),)"#,
            r#"['M2', 'µ', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2', 'a b', 'M\'1'), None, (), (('M\'1', 90),)),)"#,
            r#"['M2', 'a b', 'M\'1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2', 'M\'1', 'a b'), ('M2\'', 'M\'1\'', 'a b\''), ('M2',), ()),)"#,
            r#"['M2', 'M\'1', 'a b', 'M2\'', 'M\'1\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('µ', 'M2', 'a b'), ('µ\'', 'M2\'', 'a b\''), ('µ',), ()),)"#,
            r#"['µ', 'M2', 'a b', 'µ\'', 'M2\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('µ', '', 'M1'), None, (), ()),)"#,
            r#"['µ', '', 'M1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('µ', 'M\'1', 'a b'), None, (), (('a b', 90),)),)"#,
            r#"['µ', 'M\'1', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('a b', 'M2', 'µ'), None, (), (('µ', 90),)),)"#,
            r#"['a b', 'M2', 'µ']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('a b', '', 'M1'), ('a b\'', '\'', 'M1\''), ('a b',), ()),)"#,
            r#"['a b', '', 'M1', 'a b\'', '\'', 'M1\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('a b', 'M\'1', ''), None, (), ()),)"#,
            r#"['a b', 'M\'1', '']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('', 'M2', 'µ'), None, (), (('µ', 90),)),)"#,
            r#"['', 'M2', 'µ']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('', 'a b', 'M1'), None, (), (('M1', 90),)),)"#,
            r#"['', 'a b', 'M1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('', 'M\'1', 'a b'), ('\'', 'M\'1\'', 'a b\''), ('',), ()),)"#,
            r#"['', 'M\'1', 'a b', '\'', 'M\'1\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M\'1', 'M2', 'a b'), None, (), ()),)"#,
            r#"['M\'1', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M\'1', 'a b', 'M2'), None, (), ()),)"#,
            r#"['M\'1', 'a b', 'M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M\'1', '', 'a b'), None, (), (('a b', 90),)),)"#,
            r#"['M\'1', '', 'a b']"#,
        ),
        // rows::declarations::CapacitorUnits::names: 29 of 152.
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1',)),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2',)),)"#,
            r#"['M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ',)),)"#,
            r#"['µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b',)),)"#,
            r#"['a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', 'µ')),)"#,
            r#"['M1', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'a b')),)"#,
            r#"['M2', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', '-')),)"#,
            r#"['µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', 'M1')),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', 'M1', 'µ')),)"#,
            r#"['M1', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', 'M2', 'a b')),)"#,
            r#"['M1', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', 'µ', '-')),)"#,
            r#"['M1', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', '-', 'M1')),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'M1', 'M2')),)"#,
            r#"['M2', 'M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'M2', 'µ')),)"#,
            r#"['M2', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'µ', 'a b')),)"#,
            r#"['M2', 'µ', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'a b', '-')),)"#,
            r#"['M2', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', 'M1', 'M2')),)"#,
            r#"['µ', 'M1', 'M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', 'M2', 'µ')),)"#,
            r#"['µ', 'M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', 'µ', 'a b')),)"#,
            r#"['µ', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', 'a b', '-')),)"#,
            r#"['µ', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', 'M1', 'M1')),)"#,
            r#"['a b', 'M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', 'M2', 'M2')),)"#,
            r#"['a b', 'M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', 'µ', 'µ')),)"#,
            r#"['a b', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', 'a b', 'a b')),)"#,
            r#"['a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', '-', '-')),)"#,
            r#"['a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', 'M2', 'M1')),)"#,
            r#"['M2', 'M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', 'µ', 'M2')),)"#,
            r#"['µ', 'M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', 'a b', 'µ')),)"#,
            r#"['a b', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', '-', 'a b')),)"#,
            r#"['a b']"#,
        ),
        // rows::declarations::Taps::on: 12 of 12.
        (
            "rows::declarations::Taps::on",
            r#"('M1',)"#,
            r#"('', 'M1', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('M2',)"#,
            r#"('', 'M2', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('µ',)"#,
            r#"('', 'µ', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('a b',)"#,
            r#"('', 'a b', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('',)"#,
            r#"('', '', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('M\'1',)"#,
            r#"('', 'M\'1', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('vss',)"#,
            r#"('', 'vss', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('vdd',)"#,
            r#"('', 'vdd', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('v"dd',)"#,
            r#"('', 'v"dd', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('',)"#,
            r#"('', '', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('名',)"#,
            r#"('', '名', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('a\\b',)"#,
            r#"('', 'a\\b', 'None', '1', 'None', '', '', None)"#,
        ),
    ];

    /// Devices' names, of a row's string or not, as the rows name them.
    const NAMES: [&str; 6] = ["M1", "M2", "µ", "a b", "", "M'1"];

    fn strs(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// A Python tuple of strs, `('a',)`, `('a', 'b')`, `()`.
    fn tuple(items: &[String]) -> String {
        let written: Vec<String> = items.iter().map(|s| quoted(s)).collect();
        match written.len() {
            1 => format!("({},)", written[0]),
            _ => format!("({})", written.join(", ")),
        }
    }

    fn list(items: &[String]) -> String {
        let written: Vec<String> = items.iter().map(|s| quoted(s)).collect();
        format!("[{}]", written.join(", "))
    }

    fn halves(right: &Option<Vec<String>>) -> String {
        right.as_deref().map_or("None".to_string(), tuple)
    }

    fn rect(r: &Rect) -> String {
        format!("Rect({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1)
    }

    fn corners(r: &Rect) -> String {
        format!("({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1)
    }

    /// `itertools.product(items, repeat=count)`, in its order.
    fn product<T: Clone>(items: &[T], count: usize) -> Vec<Vec<T>> {
        let mut found = vec![Vec::new()];
        for _ in 0..count {
            found = found
                .into_iter()
                .flat_map(|head| {
                    items.iter().map(move |item| {
                        let mut next = head.clone();
                        next.push(item.clone());
                        next
                    })
                })
                .collect();
        }
        found
    }

    /// `itertools.permutations(items, count)`, in its order.
    fn permutations<T: Clone>(items: &[T], count: usize) -> Vec<Vec<T>> {
        if count == 0 {
            return vec![Vec::new()];
        }
        let mut found = Vec::new();
        for (k, item) in items.iter().enumerate() {
            let mut rest = items.to_vec();
            rest.remove(k);
            for mut tail in permutations(&rest, count - 1) {
                tail.insert(0, item.clone());
                found.push(tail);
            }
        }
        found
    }

    /// Every rectangle in 0..3, as mirrored_test.py's `SMALL`.
    fn small() -> Vec<Rect> {
        let spans = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
        let mut found = Vec::new();
        for (x0, x1) in spans {
            for (y0, y1) in spans {
                found.push(Rect::new(x0, y0, x1, y1));
            }
        }
        found
    }

    /// Each anchor of `path` held to the cases made: its inputs among
    /// them, written alike, and its answer theirs; with `all`, every case
    /// anchored.
    fn anchored(path: &str, cases: &[(String, String)], all: bool) {
        let answers: HashMap<&str, &str> = cases
            .iter()
            .map(|(inputs, answer)| (inputs.as_str(), answer.as_str()))
            .collect();
        let mut held = 0;
        for (anchor, inputs, answer) in ANCHORS {
            if *anchor != path {
                continue;
            }
            assert_eq!(answers.get(inputs), Some(answer), "{path}: {inputs}");
            held += 1;
        }
        assert!(held > 0, "{path}: no anchor");
        if all {
            assert_eq!(held, cases.len(), "{path}: every case anchored");
        }
    }

    /// The oracle of the names of a row of two halves: its left half's,
    /// then its right half's, if it has one, as `left + (right or ())`.
    fn left_then_right(left: &[String], right: &Option<Vec<String>>) -> Vec<String> {
        let mut names = left.to_vec();
        if let Some(right) = right {
            names.extend(right.iter().cloned());
        }
        names
    }

    /// A rectangle moved, in 128 bits, as Python's ints add, and back in
    /// 64, where every case's lands.
    fn shifted(r: &Rect, dx: i64, dy: i64) -> Rect {
        let at =
            |v: i64, d: i64| i64::try_from(i128::from(v) + i128::from(d)).expect("within 64 bits");
        Rect::new(at(r.x0, dx), at(r.y0, dy), at(r.x1, dx), at(r.y1, dy))
    }

    #[test]
    fn a_contacts_obstacle_is_its_name_after_native() {
        let long = "x".repeat(300);
        let names = [
            "a",
            "pair.vss.sd.0",
            "µ",
            "",
            "row.rail",
            "native.x",
            "a.b.c",
            " ",
            "M1.d.sd.12",
            "loads.R1.a",
            &long,
        ];
        let mut cases = Vec::new();
        for (k, name) in names.iter().enumerate() {
            let contact = Contact {
                name: name.to_string(),
                shape: Shape::new("", Rect::new(0, 0, 1, 1), ""),
                region: Rect::new(0, 0, 1, 1),
                kind: "sd",
                up: None,
                matched: false,
                upright: false,
                no_cuts: Vec::new(),
                scope: String::new(),
                device: String::new(),
                terminal: String::new(),
                site_key: String::new(),
                optional_site: false,
                site_region: None,
                site_orientation: physical_interface_rust_proto::ledare::Axis::AXIS_UNSPECIFIED,
                site_designated_rect: None,
                site_designated_orientation:
                    physical_interface_rust_proto::ledare::Axis::AXIS_UNSPECIFIED,
                site_mating_ends: Vec::new(),
                site_origins: Vec::new(),
                checked_site: false,
            };
            let inputs = format!("(Contact({}),)", quoted(name));
            let obstacle = contact.obstacle();
            assert_eq!(
                obstacle,
                format!("native.{name}"),
                "Contact::obstacle[{k}]: {inputs}"
            );
            cases.push((inputs, quoted(&obstacle)));
        }
        anchored("rows::native::Contact::obstacle", &cases, true);
    }

    fn tap_distances() -> Vec<TapDistance> {
        let mut found = Vec::new();
        for (distance, x, y, tolerance) in [
            (0.0, 0.0, 0.0, 5.0),
            (3000.125, 1.5, -2.25, 5.0),
            (1e10, 1e15, -1e15, 0.0),
            (0.3, 0.1, 0.2, 0.125),
            (12345.678901, -6789.123456, 98765.4321, 5.0),
            (f64::INFINITY, 0.0, 0.0, 5.0),
        ] {
            for taps in [strs(&["t"]), strs(&["below", "above"])] {
                for limit in [0, 6000, 15000, 123456, 20001] {
                    found.push(TapDistance {
                        furthest: ::taps::Furthest {
                            distance,
                            x,
                            y,
                            tolerance,
                        },
                        limit,
                        taps: taps.clone(),
                    });
                }
            }
        }
        found
    }

    fn tap_distance(t: &TapDistance) -> String {
        let f = &t.furthest;
        format!(
            "TapDistance({}, {}, {}, {}, {}, {})",
            float(f.distance),
            float(f.x),
            float(f.y),
            float(f.tolerance),
            t.limit,
            tuple(&t.taps)
        )
    }

    #[test]
    fn a_tap_distance_moves_its_furthest_point_alone() {
        let mut cases = Vec::new();
        for t in tap_distances() {
            for (dx, dy) in [(0, 0), (5, -7), ((1 << 53) + 1, -(1 << 53) - 1), (-1000, 3)] {
                let inputs = format!("({}, {dx}, {dy})", tap_distance(&t));
                // Python's float plus an int: the int as the nearest float,
                // a tie to the even, then the sum.
                let expected = TapDistance {
                    furthest: ::taps::Furthest {
                        x: t.furthest.x + dx as f64,
                        y: t.furthest.y + dy as f64,
                        ..t.furthest
                    },
                    ..t.clone()
                };
                let m = t.moved(dx, dy);
                assert_eq!(m, expected, "TapDistance::moved: {inputs}");
                let f = &m.furthest;
                cases.push((
                    inputs,
                    format!(
                        "({}, {}, {}, {}, {}, {})",
                        float(f.distance),
                        float(f.x),
                        float(f.y),
                        float(f.tolerance),
                        m.limit,
                        list(&m.taps)
                    ),
                ));
            }
        }
        assert_eq!(cases.len(), 240);
        anchored("rows::native::TapDistance::moved", &cases, false);
    }

    #[test]
    fn a_tap_distance_is_described_as_the_python_described_it() {
        let cases: Vec<(String, String)> = tap_distances()
            .iter()
            .map(|t| (format!("({},)", tap_distance(t)), quoted(&t.describe())))
            .collect();
        assert_eq!(cases.len(), 60);
        anchored("rows::native::TapDistance::describe", &cases, true);
    }

    #[test]
    fn a_ring_moves_its_columns_and_shapes_alone() {
        let small = small();
        let mut cases = Vec::new();
        for (k, pair) in product(&small, 2).into_iter().enumerate() {
            if k % 7 != 0 {
                continue;
            }
            let (left, right) = (pair[0], pair[1]);
            let ring = Ring {
                name: "r".to_string(),
                net: "vss".to_string(),
                kind: "ptap".to_string(),
                taps: ("top".to_string(), "bottom".to_string()),
                rows: strs(&["a"]),
                columns: (left, right),
                shapes: vec![
                    Shape::new("m1", left, "vss"),
                    Shape::new("tap", right, "vss"),
                ],
                around: String::new(),
            };
            for (dx, dy) in [(0, 0), (3, -2), (-5, 7)] {
                let inputs = format!("(Ring(({}, {})), {dx}, {dy})", rect(&left), rect(&right));
                let expected = Ring {
                    columns: (shifted(&left, dx, dy), shifted(&right, dx, dy)),
                    shapes: ring
                        .shapes
                        .iter()
                        .map(|s| Shape::new(&s.layer, shifted(&s.rect, dx, dy), &s.net))
                        .collect(),
                    ..ring.clone()
                };
                let m = ring.moved(dx, dy);
                assert_eq!(m, expected, "Ring::moved: {inputs}");
                let shapes: Vec<String> = m
                    .shapes
                    .iter()
                    .map(|s| {
                        format!(
                            "({}, {}, {})",
                            quoted(&s.layer),
                            corners(&s.rect),
                            quoted(&s.net)
                        )
                    })
                    .collect();
                cases.push((
                    inputs,
                    format!(
                        "(({}, {}), [{}])",
                        corners(&m.columns.0),
                        corners(&m.columns.1),
                        shapes.join(", ")
                    ),
                ));
            }
        }
        assert_eq!(cases.len(), 558);
        anchored("rows::native::Ring::moved", &cases, false);
    }

    #[test]
    fn a_row_of_transistors_names_its_halves_left_then_right() {
        let mut cases = Vec::new();
        for count in 0..4 {
            for left in product(&strs(&NAMES[..4]), count) {
                let reversed: Vec<String> = left.iter().rev().cloned().collect();
                for right in [None, Some(Vec::new()), Some(reversed), Some(strs(&["M9"]))] {
                    let row = Transistors {
                        name: String::new(),
                        left: left.clone(),
                        right: right.clone(),
                        marks: Vec::new(),
                        sd: Value::from("up"),
                        dummies: Value::Int(0),
                        butted: Value::Bool(false),
                        source: None,
                    };
                    let inputs = format!("(Transistors({}, {}),)", tuple(&left), halves(&right));
                    let names: Vec<String> = row.names().cloned().collect();
                    assert_eq!(
                        names,
                        left_then_right(&left, &right),
                        "Transistors: {inputs}"
                    );
                    cases.push((inputs, list(&names)));
                }
            }
        }
        assert_eq!(cases.len(), 340);
        anchored("rows::declarations::Transistors::names", &cases, false);
    }

    #[test]
    fn a_row_of_resistors_names_its_halves_left_then_right() {
        let mut cases = Vec::new();
        for count in 1..4 {
            for left in permutations(&strs(&NAMES), count) {
                let primed: Vec<String> = left.iter().map(|n| format!("{n}'")).collect();
                for (right, flipped) in [(None, Vec::new()), (Some(primed), left[..1].to_vec())] {
                    let row = Resistors {
                        left: left.clone(),
                        right: right.clone(),
                        name: Value::from("r"),
                        tap: Value::from("down"),
                        flipped: Value::Tuple(
                            flipped.iter().map(|n| Value::from(n.as_str())).collect(),
                        ),
                        flipped_names: flipped.clone(),
                        turned: Vec::new(),
                        source: None,
                    };
                    let inputs = format!(
                        "(Resistors({}, {}, {}),)",
                        tuple(&left),
                        halves(&right),
                        tuple(&flipped)
                    );
                    let names = row.names();
                    assert_eq!(names, left_then_right(&left, &right), "Resistors: {inputs}");
                    cases.push((inputs, list(&names)));
                }
            }
        }
        assert_eq!(cases.len(), 312);
        anchored("rows::declarations::Resistors::names", &cases, false);
    }

    #[test]
    fn a_row_of_cells_names_its_halves_left_then_right() {
        let mut cases = Vec::new();
        for count in 1..4 {
            for left in permutations(&strs(&NAMES), count) {
                let primed: Vec<String> = left.iter().map(|n| format!("{n}'")).collect();
                let last = left[left.len() - 1].clone();
                for (right, mirrored, turned) in [
                    (None, Vec::new(), Vec::new()),
                    (Some(primed), left[..1].to_vec(), Vec::new()),
                    (None, Vec::new(), vec![(last, 90)]),
                ] {
                    let row = Instances {
                        left: left.clone(),
                        right: right.clone(),
                        name: Value::from("r"),
                        mirrored: mirrored.clone(),
                        turned: turned.clone(),
                        source: None,
                    };
                    let turns: Vec<String> = turned
                        .iter()
                        .map(|(n, k)| format!("({}, {k})", quoted(n)))
                        .collect();
                    let turns = match turns.len() {
                        1 => format!("({},)", turns[0]),
                        _ => format!("({})", turns.join(", ")),
                    };
                    let inputs = format!(
                        "(Instances({}, {}, {}, {turns}),)",
                        tuple(&left),
                        halves(&right),
                        tuple(&mirrored)
                    );
                    let names = row.names();
                    assert_eq!(names, left_then_right(&left, &right), "Instances: {inputs}");
                    cases.push((inputs, list(&names)));
                }
            }
        }
        assert_eq!(cases.len(), 468);
        anchored("rows::declarations::Instances::names", &cases, false);
    }

    #[test]
    fn a_row_of_capacitor_units_names_each_capacitor_once_by_its_first_place() {
        let mut places = strs(&NAMES[..4]);
        places.push("-".to_string());
        let mut cases = Vec::new();
        for count in 1..4 {
            for row in product(&places, count) {
                if row.iter().all(|p| p == "-") {
                    continue;
                }
                let units = CapacitorUnits {
                    places: row.clone(),
                    right: None,
                    name: Value::from("u"),
                    legs: Value::from("down"),
                    turned: Vec::new(),
                    source: None,
                };
                let inputs = format!("(CapacitorUnits({}),)", tuple(&row));
                // `dict.fromkeys` of the places but "-": each once, in the
                // order of its first place.
                let mut first: Vec<String> = Vec::new();
                for place in row.iter().filter(|p| *p != "-") {
                    if !first.contains(place) {
                        first.push(place.clone());
                    }
                }
                let names = units.names();
                assert_eq!(names, first, "CapacitorUnits: {inputs}");
                cases.push((inputs, list(&names)));
            }
        }
        assert_eq!(cases.len(), 152);
        anchored("rows::declarations::CapacitorUnits::names", &cases, false);
    }

    #[test]
    fn a_row_of_taps_on_a_net_takes_the_pythons_defaults() {
        let mut nets = strs(&NAMES);
        nets.extend(strs(&["vss", "vdd", "v\"dd", "\u{85}", "名", "a\\b"]));
        let mut cases = Vec::new();
        for net in &nets {
            let t = Taps::on(net);
            let inputs = format!("({},)", quoted(net));
            // `Taps(net, source=None)`'s dataclass defaults.
            let expected = Taps {
                name: String::new(),
                net: net.clone(),
                rail_width: Value::None,
                contact_rows: Value::Int(1),
                width: Value::None,
                ring: String::new(),
                around: String::new(),
                source: None,
            };
            assert_eq!(t, expected, "Taps::on: {inputs}");
            cases.push((
                inputs,
                format!(
                    "({}, {}, {}, {}, {}, {}, {}, {})",
                    quoted(&t.name),
                    quoted(&t.net),
                    quoted(&t.rail_width.repr()),
                    quoted(&t.contact_rows.repr()),
                    quoted(&t.width.repr()),
                    quoted(&t.ring),
                    quoted(&t.around),
                    t.source.as_deref().map_or("None".to_string(), quoted)
                ),
            ));
        }
        anchored("rows::declarations::Taps::on", &cases, true);
    }
}

/// The assembled row's check of its untaken nets' metal: a pad of 0.43 by
/// 0.34 um of x that holds gf180mcuD's least area, alone, passes; another
/// net's metal across the axis 0.2 um from it, under m1's least space, or
/// 0.245 um, past the least but under the 0.255 um at which the rows draw
/// two nets' metal, is refused, in a diagram's words or a script's; its own
/// net's metal 0.2 um from it, under the space, is refused, and touching it
/// passes; and a pad under the least area is refused as its region's want
/// of room.
#[test]
fn an_untaken_nets_metal_is_held_to_the_whole_rows_space_and_area() {
    let gf = tech("gf180mcuD");
    let least = LeastRows::default();
    let pad = |net: &str, x0: i64| Shape::new("m1", Rect::new(x0, 760, x0 + 430, 1100), net);
    let row =
        |shapes: Vec<Shape>| crate::fixtures::row("nmos", Rect::new(-500, 750, 2000, 1110), shapes);
    let nets = vec!["x".to_string()];
    let room = |shapes: Vec<Shape>, script: bool| {
        untaken_room(&gf, least, &row(shapes), &nets, "nmos", script).unwrap()
    };
    assert_eq!(room(vec![pad("x", -215)], false), None);
    assert_eq!(
        room(vec![pad("x", -215), pad("y", 415)], false).expect("refused"),
        "its contact on x, which no wire, rail or strap takes, has m1 that stands 0.2 um \
         from y's, under the space at which the rows draw it, 0.255 um, where its pad grew \
         to m1's least area: give it room, with wider fingers or apart from that metal, or \
         take it by a wire of its own, `track(wire(\"x\", contacts(nmos, \"x\")))`"
    );
    let drawn = room(vec![pad("x", -215), pad("y", 460)], false).expect("refused");
    assert!(drawn.contains("stands 0.245 um from y's"), "{drawn}");
    assert_eq!(room(vec![pad("x", -215), pad("y", 470)], false), None);
    let scripted = room(vec![pad("x", -215), pad("y", 415)], true).expect("refused");
    assert!(
        scripted.ends_with(
            "or take it by routing of its own, a segment or an access from \
             `contacts(\"nmos\", \"x\")`"
        ),
        "{scripted}"
    );
    let own = room(vec![pad("x", -215), pad("x", 415)], false).expect("refused");
    assert!(
        own.contains("stands 0.2 um from more of x's, under m1's space, 0.23 um"),
        "{own}"
    );
    assert_eq!(room(vec![pad("x", -215), pad("x", 215)], false), None);
    let small = room(
        vec![Shape::new("m1", Rect::new(-130, 760, 130, 1100), "x")],
        false,
    )
    .expect("refused");
    assert!(small.contains("has m1 of 0.0884 um^2 over it"), "{small}");
}

mod resistor_row_images {
    //! Placement of `tap = "up"` resistor rows, `check_mirrored` with `tap = "up"`,
    //! and `check_images` on pairs of resistor rows (`DeclaredFrame.images`).

    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::declarations::{Capacitors, Resistors, RowImage};
    use crate::fixtures::{descriptor, inverter};

    static PLACED: AtomicU64 = AtomicU64::new(0);

    fn resistor(tech: &Tech, a: &str, b: &str, length: i64, multiplier: i64) -> Resistor {
        let rules = &tech.pdk().layout.resistors[0];
        let class = tech
            .pdk()
            .resistor_classes
            .iter()
            .find(|c| c.cell == rules.cell)
            .expect("resistor class");
        let width = if class.fixed_width_nm != 0 {
            class.fixed_width_nm
        } else {
            class.min_width_nm
        };
        Resistor {
            a: a.to_string(),
            b: b.to_string(),
            body: "vss".to_string(),
            cell: rules.cell.clone(),
            width,
            length: length.max(class.min_length_nm),
            multiplier,
        }
    }

    fn row(
        name: &str,
        left: &[&str],
        right: Option<&[&str]>,
        tap: &str,
        flipped: &[&str],
        turned: &[(&str, i64)],
        source: &str,
    ) -> Native {
        Native::Resistors(Resistors {
            left: left.iter().map(|s| s.to_string()).collect(),
            right: right.map(|r| r.iter().map(|s| s.to_string()).collect()),
            name: Value::from(name),
            tap: Value::from(tap),
            flipped: Value::Tuple(flipped.iter().map(|s| Value::from(*s)).collect()),
            flipped_names: flipped.iter().map(|s| s.to_string()).collect(),
            turned: turned.iter().map(|(n, a)| (n.to_string(), *a)).collect(),
            source: Some(source.to_string()),
        })
    }

    fn place_with(
        pdk: &str,
        resistors: &BTreeMap<String, Resistor>,
        capacitors: &BTreeMap<String, Capacitor>,
        rows: &[Native],
        images: &[RowImage],
    ) -> Placing<Placement> {
        let tech = tech(pdk);
        let devices = inverter(&descriptor(pdk), 1);
        let given = Given {
            tech: &tech,
            least: LeastRows::default(),
            devices: &devices,
            grounds: &["vss".to_string()].into(),
            resistors,
            capacitors,
            diodes: &BTreeMap::new(),
            children: Children {
                instances: &BTreeMap::new(),
                cells: &BTreeMap::new(),
                differing: &BTreeSet::new(),
                modules: &BTreeMap::new(),
                subcells: &BTreeMap::new(),
                child_interfaces: None,
            },
            matched: &BTreeSet::new(),
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &BTreeMap::new(),
            uncontacted: &crate::uncontacted::Circuit::default(),
            script: false,
            rows: (0x5e57, PLACED.fetch_add(1, Ordering::Relaxed)),
            fill_groups: &[],
            units: &BTreeMap::new(),
        };
        super::place(&given, rows, &[], None, &[], &[], &[], images)
    }

    #[test]
    fn tap_up_places_tap_above_and_mirrors_halves_on_both_pdks() {
        for pdk in ["sky130A", "gf180mcuD"] {
            let t = tech(pdk);
            let resistors = BTreeMap::from([
                ("R1".to_string(), resistor(&t, "vdd", "outp", 4000, 1)),
                ("R2".to_string(), resistor(&t, "vdd", "outn", 4000, 1)),
            ]);
            let rows = [row(
                "loads",
                &["R1"],
                Some(&["R2"]),
                "up",
                &[],
                &[],
                "r.stk:1",
            )];
            let placed = place_with(pdk, &resistors, &BTreeMap::new(), &rows, &[])
                .expect("tap='up' mirrored resistor row places");
            let rail = placed.rows[0].rail.as_ref().expect("tap rail").shape.rect;
            let body = &t.pdk().layout.resistors[0].body;
            let bodies: Vec<Rect> = placed
                .shapes
                .iter()
                .filter(|s| s.layer == *body)
                .map(|s| s.rect)
                .collect();
            assert_eq!(bodies.len(), 2, "{pdk}");
            for rect in &bodies {
                assert!(
                    rect.y1 < rail.y0,
                    "{pdk}: body {rect:?} below rail {rail:?}"
                );
            }
        }
    }

    #[test]
    fn check_images_accepts_opposite_taps_and_refuses_mismatches() {
        for pdk in ["sky130A", "gf180mcuD"] {
            let t = tech(pdk);
            let resistors = BTreeMap::from([
                ("R1".to_string(), resistor(&t, "vdd", "outp", 4000, 1)),
                ("R2".to_string(), resistor(&t, "vdd", "outn", 4000, 1)),
                ("R3".to_string(), resistor(&t, "vdd", "outp", 4000, 1)),
                ("R4".to_string(), resistor(&t, "vdd", "outn", 4000, 1)),
                ("Rlong".to_string(), resistor(&t, "vdd", "outn", 8000, 1)),
                ("Rtwo".to_string(), resistor(&t, "vdd", "outn", 4000, 2)),
            ]);
            let cap_rules = &t.pdk().layout.capacitors[0];
            let capacitors = BTreeMap::from([(
                "C1".to_string(),
                Capacitor {
                    a: "outp".to_string(),
                    b: "vss".to_string(),
                    cell: cap_rules.cell.clone(),
                    width: 5000,
                    length: 5000,
                    multiplier: 1,
                },
            )]);

            // Upright mirror_y with opposite taps passes.
            let upright = [
                row("top", &["R1", "R3"], None, "down", &[], &[], "r.stk:1"),
                row(
                    "bot",
                    &["R2", "R4"],
                    None,
                    "up",
                    &["R2", "R4"],
                    &[],
                    "r.stk:2",
                ),
            ];
            place_with(
                pdk,
                &resistors,
                &capacitors,
                &upright,
                &[RowImage {
                    a: 0,
                    b: 1,
                    across: false,
                }],
            )
            .expect("upright mirror_y passes");

            // Quarter-turned 90/90 under mirror_y passes.
            let q_my = [
                row("top", &["R1"], None, "down", &[], &[("R1", 90)], "r.stk:1"),
                row("bot", &["R2"], None, "up", &[], &[("R2", 90)], "r.stk:2"),
            ];
            place_with(
                pdk,
                &resistors,
                &capacitors,
                &q_my,
                &[RowImage {
                    a: 0,
                    b: 1,
                    across: false,
                }],
            )
            .expect("quarter-turned mirror_y passes");

            // Quarter-turned 90/270 under half_turn passes (even width).
            let q_ht = [
                row("top", &["R1"], None, "down", &[], &[("R1", 90)], "r.stk:1"),
                row("bot", &["R2"], None, "up", &[], &[("R2", 270)], "r.stk:2"),
            ];
            place_with(
                pdk,
                &resistors,
                &capacitors,
                &q_ht,
                &[RowImage {
                    a: 0,
                    b: 1,
                    across: true,
                }],
            )
            .expect("quarter-turned half_turn passes");

            // Refusal: self-image.
            let self_err = place_with(
                pdk,
                &resistors,
                &capacitors,
                &[row("top", &["R1"], None, "down", &[], &[], "r.stk:1")],
                &[RowImage {
                    a: 0,
                    b: 0,
                    across: false,
                }],
            )
            .unwrap_err();
            assert!(
                format!("{self_err:?}").contains("can't be its own top-to-bottom image"),
                "{pdk}: {self_err:?}"
            );

            // Refusal: same tap side.
            let same_tap = [
                row("top", &["R1"], None, "down", &[], &[], "r.stk:1"),
                row("bot", &["R2"], None, "down", &["R2"], &[], "r.stk:2"),
            ];
            let tap_err = place_with(
                pdk,
                &resistors,
                &capacitors,
                &same_tap,
                &[RowImage {
                    a: 0,
                    b: 1,
                    across: false,
                }],
            )
            .unwrap_err();
            assert!(
                format!("{tap_err:?}").contains(
                    r#"their taps both stand down: write `tap = \"up\"` on bot (taps inward) or on top (taps outward)"#
                ),
                "{pdk}: {tap_err:?}"
            );

            // Refusal: mismatched length.
            let diff_len = [
                row("top", &["R1"], None, "down", &[], &[], "r.stk:1"),
                row("bot", &["Rlong"], None, "up", &["Rlong"], &[], "r.stk:2"),
            ];
            let len_err = place_with(
                pdk,
                &resistors,
                &capacitors,
                &diff_len,
                &[RowImage {
                    a: 0,
                    b: 1,
                    across: false,
                }],
            )
            .unwrap_err();
            assert!(
                format!("{len_err:?}").contains("differ, so their rows can't be images"),
                "{pdk}: {len_err:?}"
            );

            // Refusal: mismatched strip count (multiplier).
            let diff_m = [
                row("top", &["R1"], None, "down", &[], &[], "r.stk:1"),
                row("bot", &["Rtwo"], None, "up", &["Rtwo"], &[], "r.stk:2"),
            ];
            let m_err = place_with(
                pdk,
                &resistors,
                &capacitors,
                &diff_m,
                &[RowImage {
                    a: 0,
                    b: 1,
                    across: false,
                }],
            )
            .unwrap_err();
            assert!(
                format!("{m_err:?}").contains("differ, so their rows can't be images"),
                "{pdk}: {m_err:?}"
            );

            // Refusal: resistor row paired with capacitor row.
            let mixed = [
                row("top", &["R1"], None, "down", &[], &[], "r.stk:1"),
                Native::Capacitors(Capacitors {
                    names: vec!["C1".to_string()],
                    name: Value::from("cap"),
                    contacts: Value::from("left"),
                    turned: Vec::new(),
                    source: Some("r.stk:2".to_string()),
                }),
            ];
            let mix_err = place_with(
                pdk,
                &resistors,
                &capacitors,
                &mixed,
                &[RowImage {
                    a: 0,
                    b: 1,
                    across: false,
                }],
            )
            .unwrap_err();
            assert!(
                format!("{mix_err:?}").contains(
                    "both are rows of a capacitor or of capacitor units, both are rows of \
                     resistors, or both are rows of transistors"
                ),
                "{pdk}: {mix_err:?}"
            );
        }
    }

    #[test]
    fn half_turn_accepts_odd_width_gf180_resistors_and_keeps_ownership() {
        let t = tech("gf180mcuD");
        let cell = t.pdk().layout.resistors[0].cell.clone();
        let odd = |a: &str, b: &str, length: i64| Resistor {
            a: a.to_string(),
            b: b.to_string(),
            body: "vss".to_string(),
            cell: cell.clone(),
            width: 1005,
            length,
            multiplier: 1,
        };
        let resistors = BTreeMap::from([
            ("R1".to_string(), odd("vss", "outn1", 5000)),
            ("R2".to_string(), odd("vss", "outp1", 5000)),
            ("R3".to_string(), odd("vss", "outn2", 5005)),
            ("R4".to_string(), odd("vss", "outp2", 5005)),
        ]);
        let pair = [RowImage {
            a: 0,
            b: 1,
            across: true,
        }];

        // Quarter-turned 90/270 at 1,005 nm wide (2 contacts per head, off
        // midpoint) passes for both inward and outward taps, keeping R2's
        // terminal names, nets and head contact locations.
        for (top_tap, bot_tap) in [("down", "up"), ("up", "down")] {
            let rows = [
                row("top", &["R1"], None, top_tap, &[], &[("R1", 90)], "r.stk:1"),
                row(
                    "bot",
                    &["R2"],
                    None,
                    bot_tap,
                    &[],
                    &[("R2", 270)],
                    "r.stk:2",
                ),
            ];
            let placed = place_with("gf180mcuD", &resistors, &BTreeMap::new(), &rows, &pair)
                .unwrap_or_else(|err| {
                    panic!("{top_tap}/{bot_tap} 1005 nm half_turn failed: {err:?}")
                });
            let bot = placed
                .rows
                .iter()
                .find(|r| r.name == "bot")
                .expect("bot row");
            let a = bot
                .contacts
                .iter()
                .find(|c| c.name == "bot.R2.a")
                .expect("bot.R2.a");
            let b = bot
                .contacts
                .iter()
                .find(|c| c.name == "bot.R2.b")
                .expect("bot.R2.b");
            assert_eq!(a.shape.net, "vss");
            assert_eq!(b.shape.net, "outp1");
            assert!(a.shape.rect.cx() > b.shape.rect.cx(), "270 puts a on right");
            let a_cuts: Vec<_> = placed
                .shapes
                .iter()
                .filter(|s| {
                    s.layer == "contact" && s.net == "vss" && a.shape.rect.contains(&s.rect)
                })
                .collect();
            let b_cuts: Vec<_> = placed
                .shapes
                .iter()
                .filter(|s| {
                    s.layer == "contact" && s.net == "outp1" && b.shape.rect.contains(&s.rect)
                })
                .collect();
            assert_eq!(a_cuts.len(), 2, "{top_tap}/{bot_tap}: 2 contacts in R2.a");
            assert_eq!(b_cuts.len(), 2, "{top_tap}/{bot_tap}: 2 contacts in R2.b");
        }

        // Single-contact head (ppolyf_u at 805 nm wide, off midpoint) populates
        // `Placement.sized` and keeps R2's device/terminal cut ownership.
        let lone_resistors = BTreeMap::from([
            (
                "R1".to_string(),
                Resistor {
                    cell: "ppolyf_u".to_string(),
                    width: 805,
                    ..odd("vss", "outn1", 5000)
                },
            ),
            (
                "R2".to_string(),
                Resistor {
                    cell: "ppolyf_u".to_string(),
                    width: 805,
                    ..odd("vss", "outp1", 5000)
                },
            ),
        ]);
        let lone_rows = [
            row("top", &["R1"], None, "down", &[], &[("R1", 90)], "r.stk:1"),
            row("bot", &["R2"], None, "up", &[], &[("R2", 270)], "r.stk:2"),
        ];
        let lone_placed = place_with(
            "gf180mcuD",
            &lone_resistors,
            &BTreeMap::new(),
            &lone_rows,
            &pair,
        )
        .expect("805 nm lone-cut half_turn passes");
        let bot = lone_placed
            .rows
            .iter()
            .find(|r| r.name == "bot")
            .expect("bot row");
        let a = bot
            .contacts
            .iter()
            .find(|c| c.name == "bot.R2.a")
            .expect("bot.R2.a");
        let b = bot
            .contacts
            .iter()
            .find(|c| c.name == "bot.R2.b")
            .expect("bot.R2.b");
        let r2_a_sized: Vec<_> = lone_placed
            .sized
            .iter()
            .filter(|s| s.device == "R2" && s.terminal == "a")
            .collect();
        let r2_b_sized: Vec<_> = lone_placed
            .sized
            .iter()
            .filter(|s| s.device == "R2" && s.terminal == "b")
            .collect();
        assert_eq!(r2_a_sized.len(), 1, "R2.a lone cut in sized");
        assert_eq!(r2_b_sized.len(), 1, "R2.b lone cut in sized");
        assert_eq!(r2_a_sized[0].cut.net, "vss");
        assert_eq!(r2_b_sized[0].cut.net, "outp1");
        assert!(a.shape.rect.contains(&r2_a_sized[0].cut.rect));
        assert!(b.shape.rect.contains(&r2_b_sized[0].cut.rect));

        // Upright 0/180 and odd-length 5,005 nm under half_turn also pass.
        let upright = [
            row("top", &["R3"], None, "down", &[], &[], "r.stk:1"),
            row("bot", &["R4"], None, "up", &["R4"], &[], "r.stk:2"),
        ];
        place_with("gf180mcuD", &resistors, &BTreeMap::new(), &upright, &pair)
            .expect("upright 1005x5005 half_turn passes");

        // Multi-device mixed upright + quarter-turned row at 1,005 nm passes.
        let mixed_resistors = BTreeMap::from([
            ("R1".to_string(), odd("vss", "outn1", 5000)),
            ("R2".to_string(), odd("vss", "outn2", 5000)),
            ("R3".to_string(), odd("vss", "outp2", 5000)),
            ("R4".to_string(), odd("vss", "outp1", 5000)),
        ]);
        let multi = [
            row(
                "top",
                &["R1", "R2"],
                None,
                "down",
                &[],
                &[("R2", 90)],
                "r.stk:1",
            ),
            row(
                "bot",
                &["R3", "R4"],
                None,
                "up",
                &["R4"],
                &[("R3", 270)],
                "r.stk:2",
            ),
        ];
        place_with(
            "gf180mcuD",
            &mixed_resistors,
            &BTreeMap::new(),
            &multi,
            &pair,
        )
        .expect("multi-device mixed 1005 nm half_turn passes");

        // Mismatched orientation (90 vs upright) is still refused.
        let bad = [
            row("top", &["R1"], None, "down", &[], &[("R1", 90)], "r.stk:1"),
            row("bot", &["R2"], None, "up", &["R2"], &[], "r.stk:2"),
        ];
        let err = place_with("gf180mcuD", &resistors, &BTreeMap::new(), &bad, &pair).unwrap_err();
        assert!(
            format!("{err:?}").contains("both upright or both quarter-turned"),
            "{err:?}"
        );
    }
}

/// Narrow finger widths are checked up front across all rows of a single
/// frame and across all frames of a multi-frame layout, reporting every
/// offending device once per row as structured `Problem`s in deterministic
/// order (frame order, row order, left-to-right first-appearance order within
/// each row), with the finger width, the binding PDK minimum, and a hint to
/// widen the fingers.
#[test]
fn narrow_fingers_report_every_offending_device_across_rows_and_frames() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let gf = tech("gf180mcuD");
    let make =
        |polarity: Polarity, bulk: &str, d: &str, s: &str, width_nm: i64, fingers: i32| Mosfet {
            d: d.into(),
            g: "in".into(),
            s: s.into(),
            b: bulk.into(),
            cell: if polarity == Polarity::NMOS {
                "nfet_03v3".into()
            } else {
                "pfet_03v3".into()
            },
            device_class: "core".into(),
            polarity: polarity.into(),
            finger_width_nm: width_nm,
            length_nm: 280,
            fingers,
            multiplier: 1,
            ..Default::default()
        };
    let devices: Devices = [
        // Narrow flared widths (220..355 nm) place cleanly on gf180mcuD.
        (
            "MP_FLARE".into(),
            make(Polarity::PMOS, "vdd", "out", "vdd", 300, 2),
        ),
        (
            "MN_FLARE".into(),
            make(Polarity::NMOS, "vss", "out", "vss", 220, 2),
        ),
        // Widths below minimum diffusion width (220 nm on gf180mcuD) are
        // reported together across all rows and frames.
        (
            "MP1".into(),
            make(Polarity::PMOS, "vdd", "out", "vdd", 215, 2),
        ),
        (
            "MP2".into(),
            make(Polarity::PMOS, "vdd", "out", "vdd", 360, 2),
        ),
        (
            "MN1".into(),
            make(Polarity::NMOS, "vss", "out", "vss", 200, 2),
        ),
        (
            "MN2".into(),
            make(Polarity::NMOS, "vss", "out", "vss", 180, 2),
        ),
        (
            "MN3".into(),
            make(Polarity::NMOS, "vss", "out", "vss", 210, 1),
        ),
        // For impossible ~ join with below-min-diff fingers: M_A has both ends
        // on a, M_B has ends on b and vss (no shared net).
        ("M_A".into(), make(Polarity::NMOS, "vss", "a", "a", 200, 1)),
        (
            "M_B".into(),
            make(Polarity::NMOS, "vss", "b", "vss", 200, 1),
        ),
    ]
    .into_iter()
    .collect();
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let given = Given {
        tech: &gf,
        least: LeastRows::default(),
        devices: &devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        grounds: &grounds,
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };

    let tap = |name: &str, net: &str| {
        Native::Cell(CellRow::Taps(Taps {
            name: name.into(),
            ..Taps::on(net)
        }))
    };
    let mos =
        |name: &str, left: &[&str], right: Option<&[&str]>, sd: &str, source: Option<&str>| {
            Native::Cell(CellRow::Transistors(Transistors {
                name: name.into(),
                left: left.iter().map(|s| (*s).to_string()).collect(),
                right: right.map(|r| r.iter().map(|s| (*s).to_string()).collect()),
                marks: Vec::new(),
                sd: Value::from(sd),
                dummies: Value::Int(0),
                butted: Value::Bool(false),
                source: source.map(str::to_string),
            }))
        };
    let problem = |path: &str, device: &str, width: i64, least: i64| Problem {
        path: path.into(),
        wrong: format!(
            "{device} has fingers {width} nm wide, narrower than minimum diffusion width on \
             gf180mcuD (at least {least} nm)"
        ),
        valid: format!("widen its fingers to at least {least} nm"),
    };

    // Flared narrow widths (220 nm, 300 nm) place cleanly on gf180mcuD.
    let flared_rows = vec![
        tap("vdd", "vdd"),
        mos(
            "pmos",
            &["MP_FLARE", "MP2"],
            None,
            "up",
            Some("sampler.stk:8"),
        ),
        mos(
            "nmos",
            &["MN_FLARE"],
            Some(&["MN_FLARE"]),
            "down",
            Some("sampler.stk:9"),
        ),
        tap("vss", "vss"),
    ];
    place(&given, &flared_rows, &[], None, &[], &[], &[], &[])
        .expect("220 nm and 300 nm flare cleanly on gf180mcuD");

    // Single frame: two transistor rows, multiple below-min-diff widths
    // (215, 200, 180, 210 nm), one passing width (360 nm), and MN1 repeated
    // across the mirror axis (listed once for that row).
    let single_rows = vec![
        tap("vdd", "vdd"),
        mos("pmos", &["MP1", "MP2"], None, "up", Some("sampler.stk:10")),
        mos(
            "nmos",
            &["MN1", "MN2"],
            Some(&["MN2", "MN1"]),
            "down",
            Some("sampler.stk:18"),
        ),
        mos("tail", &["MN3"], None, "down", None),
        tap("vss", "vss"),
    ];
    let err = place(&given, &single_rows, &[], None, &[], &[], &[], &[]).unwrap_err();
    assert_eq!(
        err,
        Failure::Problems {
            problems: vec![
                problem("rows[1]", "MP1", 215, 220),
                problem("rows[2]", "MN1", 200, 220),
                problem("rows[2]", "MN2", 180, 220),
                problem("rows[3]", "MN3", 210, 220),
            ],
            frame: String::new(),
            index: 0,
        }
    );

    // Multi-frame: offending devices in both frames are reported together as
    // structured per-frame problems, in frame order left to right.
    let left_frame = Frame {
        name: "left".into(),
        rows: vec![
            tap("vdd_l", "vdd"),
            mos("pmos_l", &["MP1"], None, "up", Some("amp.stk:12")),
        ],
        gaps: Vec::new(),
        images: Vec::new(),
    };
    let right_frame = Frame {
        name: "right".into(),
        rows: vec![
            mos("nmos_r", &["MN2", "MN3"], None, "down", Some("amp.stk:24")),
            tap("vss_r", "vss"),
        ],
        gaps: Vec::new(),
        images: Vec::new(),
    };
    let err = place_frames(
        &given,
        &[Some(left_frame.clone()), Some(right_frame)],
        &[],
        &Value::from("top"),
        &[],
        None,
        None,
        &[],
        &[],
    )
    .unwrap_err();
    assert_eq!(
        err,
        Failure::FramesProblems(vec![
            FrameProblems {
                problems: vec![problem("rows[1]", "MP1", 215, 220)],
                frame: "left".into(),
                index: 0,
            },
            FrameProblems {
                problems: vec![
                    problem("rows[0]", "MN2", 180, 220),
                    problem("rows[0]", "MN3", 210, 220),
                ],
                frame: "right".into(),
                index: 1,
            },
        ])
    );

    // Multi-frame ordering: declaration problems in a later frame are
    // reported before aggregating finger-width problems from an earlier frame.
    let bad_right = Frame {
        name: "right".into(),
        rows: vec![
            mos(
                "bad_r",
                &["NO_SUCH_DEVICE"],
                None,
                "down",
                Some("amp.stk:30"),
            ),
            tap("vss_r", "vss"),
        ],
        gaps: Vec::new(),
        images: Vec::new(),
    };
    let err = place_frames(
        &given,
        &[Some(left_frame), Some(bad_right)],
        &[],
        &Value::from("top"),
        &[],
        None,
        None,
        &[],
        &[],
    )
    .unwrap_err();
    let Failure::Problems {
        problems: decl_problems,
        frame: bad_frame,
        index: bad_index,
    } = err
    else {
        panic!("expected declaration problem from frame 1, got {err:?}");
    };
    assert_eq!((bad_frame.as_str(), bad_index), ("right", 1));
    assert!(
        decl_problems
            .iter()
            .any(|p| p.wrong.contains("NO_SUCH_DEVICE")),
        "expected unknown-device problem, got {decl_problems:?}"
    );

    // Single-frame ordering: planning failures (such as an impossible `~`
    // diffusion join) are reported before finger-width refusals.
    let impossible_join = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "bad_join".into(),
            left: vec!["M_A".into(), "M_B".into()],
            right: None,
            marks: vec!["~".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some("join.stk:7".into()),
        })),
        tap("vss", "vss"),
    ];
    let err = place(&given, &impossible_join, &[], None, &[], &[], &[], &[]).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected planning refusal for impossible join, got {err:?}");
    };
    assert!(
        words.contains("M_A ~ M_B") && words.contains("share diffusion"),
        "expected impossible-join message, got {words}"
    );

    // Boundary: a device at exactly the PDK's least contact width (360 nm on
    // gf180mcuD) passes the finger-width check and places cleanly.
    let ok_rows = vec![
        tap("vdd", "vdd"),
        mos("pmos_ok", &["MP2"], None, "up", Some("ok.stk:5")),
    ];
    place(&given, &ok_rows, &[], None, &[], &[], &[], &[])
        .expect("360 nm fits contacts on gf180mcuD");
}

/// A butted row flares narrow fingers (220–415 nm on gf180mcuD) to the
/// butted contact-column height (420 nm) on butted runs while keeping
/// `/`-separated middle runs at their own ordinary threshold, refuses widths
/// below `tech.width("diff")` (220 nm) in declaration order, and still
/// refuses ineligible butted rows before finger-width advice.
#[test]
fn narrow_fingers_in_butted_rows_use_planned_runs_and_strictest_limit() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let gf = tech("gf180mcuD");
    let make = |d: &str, s: &str, width_nm: i64, fingers: i32| Mosfet {
        d: d.into(),
        g: "in".into(),
        s: s.into(),
        b: "vss".into(),
        cell: "nfet_03v3".into(),
        device_class: "core".into(),
        polarity: Polarity::NMOS.into(),
        finger_width_nm: width_nm,
        length_nm: 280,
        fingers,
        multiplier: 1,
        ..Default::default()
    };
    let devices: Devices = [
        // Two flared outer runs (400 nm and 350 nm, flaring to 420 nm) around
        // a straight 360 nm middle run separated by `/`.
        ("ML".into(), make("a", "vss", 400, 1)),
        ("MM".into(), make("b", "c", 360, 1)),
        ("MR".into(), make("d", "vss", 350, 1)),
        // Mirrored butted row: flared 400 nm outer runs, straight 360 nm inner runs.
        ("MOL".into(), make("x", "vss", 400, 1)),
        ("MIL".into(), make("y", "z", 360, 1)),
        ("MIR".into(), make("y", "z", 360, 1)),
        ("MOR".into(), make("x", "vss", 400, 1)),
        // Repeated narrow device at 220 nm flares cleanly in both middle and outer runs.
        ("MREP220".into(), make("p", "vss", 220, 2)),
        ("MOK".into(), make("r", "vss", 500, 1)),
        // Below-min-diff devices (< 220 nm on gf180mcuD) are still refused in
        // left-to-right declaration order.
        ("MBAD1".into(), make("q", "vss", 215, 2)),
        ("MBAD2".into(), make("w", "x", 180, 1)),
        // Narrow device with neither terminal on bulk, for testing an
        // ineligible butted row.
        ("MNOBULK".into(), make("u", "v", 200, 1)),
    ]
    .into_iter()
    .collect();
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let given = Given {
        tech: &gf,
        least: LeastRows::default(),
        devices: &devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        grounds: &grounds,
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };

    let diff_problem = |path: &str, device: &str, width: i64| Problem {
        path: path.into(),
        wrong: format!(
            "{device} has fingers {width} nm wide, narrower than minimum diffusion width on \
             gf180mcuD (at least 220 nm)"
        ),
        valid: "widen its fingers to at least 220 nm".into(),
    };

    let tap = |name: &str, net: &str| {
        Native::Cell(CellRow::Taps(Taps {
            name: name.into(),
            ..Taps::on(net)
        }))
    };

    // Two flared outer runs (ML 400 nm, MR 350 nm) and a straight 360 nm
    // middle run (MM) separated by `/` now place cleanly.
    let outer_and_middle = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "nmos".into(),
            left: vec!["ML".into(), "MM".into(), "MR".into()],
            right: None,
            marks: vec!["/".into(), "/".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:10".into()),
        })),
        tap("vss", "vss"),
    ];
    place(&given, &outer_and_middle, &[], None, &[], &[], &[], &[])
        .expect("400 nm and 350 nm butted outer runs flare cleanly");

    // Mirrored butted row: 400 nm outer runs flare cleanly alongside 360 nm inner runs.
    let mirrored_butted = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "mir".into(),
            left: vec!["MOL".into(), "MIL".into()],
            right: Some(vec!["MIR".into(), "MOR".into()]),
            marks: vec!["/".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:20".into()),
        })),
        tap("vss", "vss"),
    ];
    place(&given, &mirrored_butted, &[], None, &[], &[], &[], &[])
        .expect("mirrored 400 nm butted outer runs flare cleanly");

    // Repeated narrow device at 220 nm flares cleanly in both runs.
    let rep_220 = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "rep220".into(),
            left: vec!["MOK".into(), "MREP220".into(), "MREP220".into()],
            right: None,
            marks: vec!["/".into(), "/".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:30".into()),
        })),
        tap("vss", "vss"),
    ];
    place(&given, &rep_220, &[], None, &[], &[], &[], &[])
        .expect("220 nm repeated device in butted row flares cleanly");

    // 220 nm flared row with dummies=1, butted=true, and sd="down" places cleanly.
    let dummied_220 = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "dum220".into(),
            left: vec!["MREP220".into()],
            right: None,
            marks: Vec::new(),
            sd: Value::from("down"),
            dummies: Value::Int(1),
            butted: Value::Bool(true),
            source: Some("butted.stk:35".into()),
        })),
        tap("vss", "vss"),
    ];
    place(&given, &dummied_220, &[], None, &[], &[], &[], &[])
        .expect("220 nm dummied butted sd=down row flares cleanly");

    // Repeated below-min-diff device keeps declaration order (MBAD1 listed
    // once before MBAD2).
    let order_row = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "order".into(),
            left: vec!["MOK".into(), "MBAD1".into(), "MBAD2".into(), "MBAD1".into()],
            right: None,
            marks: vec!["/".into(), "/".into(), "/".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:40".into()),
        })),
        tap("vss", "vss"),
    ];
    let err = place(&given, &order_row, &[], None, &[], &[], &[], &[]).unwrap_err();
    assert_eq!(
        err,
        Failure::Problems {
            problems: vec![
                diff_problem("rows[0]", "MBAD1", 215),
                diff_problem("rows[0]", "MBAD2", 180),
            ],
            frame: String::new(),
            index: 0,
        }
    );

    // Ineligible butted row: a below-min-diff (200 nm) device with neither
    // outer end on bulk must report the outer-end bulk refusal rather than
    // advising widening to 220 nm.
    let no_bulk_end = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "nobulk".into(),
            left: vec!["MNOBULK".into()],
            right: None,
            marks: Vec::new(),
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:45".into()),
        })),
        tap("vss", "vss"),
    ];
    let err = place(&given, &no_bulk_end, &[], None, &[], &[], &[], &[]).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected butted outer-end refusal, got {err:?}");
    };
    assert!(
        words.contains("a butted row's outer ends are")
            && words.contains("a butted tap butts a source on its body's net, vss"),
        "unexpected error: {words}"
    );
}

/// On sky130A (whose deck forbids an n-well with a hole, `nwell.6`), a frame
/// with both a forbidden nested guard ring and a narrow transistor refuses
/// the forbidden ring rather than hiding it behind finger-width advice.
#[test]
fn forbidden_nested_guard_ring_precedes_narrow_finger_advice() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let sky = tech("sky130A");
    let make = |polarity: Polarity, bulk: &str, width_nm: i64| Mosfet {
        d: "out".into(),
        g: "in".into(),
        s: bulk.into(),
        b: bulk.into(),
        cell: if polarity == Polarity::NMOS {
            "sky130_fd_pr__nfet_01v8".into()
        } else {
            "sky130_fd_pr__pfet_01v8".into()
        },
        device_class: "core".into(),
        polarity: polarity.into(),
        finger_width_nm: width_nm,
        length_nm: 150,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    let devices: Devices = [
        ("MN1".into(), make(Polarity::NMOS, "vss", 200)),
        ("MP1".into(), make(Polarity::PMOS, "vdd", 420)),
    ]
    .into_iter()
    .collect();
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let given = Given {
        tech: &sky,
        least: LeastRows::default(),
        devices: &devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        grounds: &grounds,
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };
    let ring_tap = |name: &str, net: &str, ring: &str, around: &str| {
        Native::Cell(CellRow::Taps(Taps {
            name: name.into(),
            ring: ring.into(),
            around: around.into(),
            source: Some("ring.stk:5".into()),
            ..Taps::on(net)
        }))
    };
    let rows = vec![
        Native::Cell(CellRow::Taps(Taps {
            name: "ptap".into(),
            ..Taps::on("vdd")
        })),
        Native::Cell(CellRow::Transistors(Transistors {
            name: "pmos".into(),
            left: vec!["MP1".into()],
            right: None,
            marks: Vec::new(),
            sd: Value::from("up"),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some("ring.stk:3".into()),
        })),
        ring_tap("outer_top", "vdd", "outer", "inner"),
        ring_tap("inner_top", "vss", "inner", ""),
        Native::Cell(CellRow::Transistors(Transistors {
            name: "nmos".into(),
            left: vec!["MN1".into()],
            right: None,
            marks: Vec::new(),
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some("ring.stk:8".into()),
        })),
        ring_tap("inner_bot", "vss", "inner", ""),
        ring_tap("outer_bot", "vdd", "outer", "inner"),
    ];
    let err = place(&given, &rows, &[], None, &[], &[], &[], &[]).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected nwell.6 nested guard-ring refusal, got {err:?}");
    };
    assert!(
        words.contains("n-well with a hole in it") && words.contains("nwell.6"),
        "unexpected error: {words}"
    );
}

/// Transistor row pairs in `DeclaredFrame.images` (emitted for subcells
/// claiming top-to-bottom transistor credit under whole-frame `mirror_y`) are
/// checked against their placed geometry (`check_transistor_images`) on both
/// PDKs: valid opposite-`sd` mirrored rows pass; differing diffusion sharing
/// (`L1 . M1 . R1` vs `L2 / M2 / R2`), same `sd`, differing finger counts,
/// differing transistor kind/polarity, and self-pairing are all refused.
#[test]
fn transistor_row_images_verified_on_placed_geometry_both_pdks() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let make = |pdk: &str, polarity: Polarity, d: &str, g: &str, fingers: i32| {
        let bulk = if polarity == Polarity::NMOS {
            "vss"
        } else {
            "vdd"
        };
        let (cell, width, length) = match (pdk, polarity) {
            ("gf180mcuD", Polarity::NMOS) => ("nfet_03v3", 1000, 500),
            ("gf180mcuD", Polarity::PMOS) => ("pfet_03v3", 1000, 500),
            ("sky130A", Polarity::NMOS) => ("sky130_fd_pr__nfet_01v8", 1000, 500),
            ("sky130A", Polarity::PMOS) => ("sky130_fd_pr__pfet_01v8", 1000, 500),
            _ => unreachable!(),
        };
        Mosfet {
            d: d.into(),
            g: g.into(),
            s: bulk.into(),
            b: bulk.into(),
            cell: cell.into(),
            device_class: "core".into(),
            polarity: polarity.into(),
            finger_width_nm: width,
            length_nm: length,
            fingers,
            multiplier: 1,
            ..Default::default()
        }
    };
    let mos_row = |name: &str, left: &[&str], marks: &[&str], sd: &str| {
        Native::Cell(CellRow::Transistors(Transistors {
            name: name.into(),
            left: left.iter().map(|s| (*s).into()).collect(),
            right: None,
            marks: marks.iter().map(|s| (*s).into()).collect(),
            sd: Value::from(sd),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some("sub.stk:1".into()),
        }))
    };

    for pdk in ["gf180mcuD", "sky130A"] {
        let t = tech(pdk);
        let devices: Devices = [
            ("M1".into(), make(pdk, Polarity::NMOS, "outn", "inp", 2)),
            ("M2".into(), make(pdk, Polarity::NMOS, "outp", "inn", 2)),
            ("L1".into(), make(pdk, Polarity::NMOS, "vss", "inp", 2)),
            ("R1".into(), make(pdk, Polarity::NMOS, "vss", "inp", 2)),
            ("L2".into(), make(pdk, Polarity::NMOS, "vss", "inn", 2)),
            ("R2".into(), make(pdk, Polarity::NMOS, "vss", "inn", 2)),
            ("L2W".into(), make(pdk, Polarity::NMOS, "vss", "inn", 4)),
            ("MP2".into(), make(pdk, Polarity::PMOS, "outp", "inn", 2)),
        ]
        .into_iter()
        .collect();
        let grounds: Grounds = ["vss".to_string()].into_iter().collect();
        let empty_res = BTreeMap::new();
        let empty_cap = BTreeMap::new();
        let empty_dio = BTreeMap::new();
        let empty_inst = BTreeMap::new();
        let empty_cells = BTreeMap::new();
        let empty_mods = BTreeMap::new();
        let empty_sub = BTreeMap::new();
        let empty_units = BTreeMap::new();
        let empty_set = BTreeSet::new();
        let empty_untaken = BTreeMap::new();
        let empty_uncontacted = uncontacted::Circuit::default();
        let given = Given {
            tech: &t,
            least: LeastRows::default(),
            devices: &devices,
            resistors: &empty_res,
            capacitors: &empty_cap,
            diodes: &empty_dio,
            grounds: &grounds,
            matched: &empty_set,
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &empty_untaken,
            uncontacted: &empty_uncontacted,
            rows: (0, 0),
            children: Children {
                instances: &empty_inst,
                cells: &empty_cells,
                differing: &empty_set,
                modules: &empty_mods,
                subcells: &empty_sub,
                child_interfaces: None,
            },
            fill_groups: &[],
            units: &empty_units,
            script: false,
        };
        let tie = Native::Cell(CellRow::Taps(Taps {
            name: "tie".into(),
            ..Taps::on("vss")
        }));
        let pair_img = [RowImage {
            a: 0,
            b: 2,
            across: false,
        }];

        // 1. Valid opposite-sd mirrored pair (`L1 . M1 . R1` over `L2 . M2 . R2`).
        let valid = [
            mos_row("upper", &["L1", "M1", "R1"], &[".", "."], "up"),
            tie.clone(),
            mos_row("lower", &["L2", "M2", "R2"], &[".", "."], "down"),
        ];
        place(&given, &valid, &[], None, &[], &[], &[], &pair_img)
            .unwrap_or_else(|e| panic!("{pdk}: valid transistor images refused: {e:?}"));

        // 1b. Equivalent diffusion syntax (`L1 . M1 . R1` over `L2 M2 R2`):
        // equal-width devices with contacted shared diffusion produce identical
        // reflected geometry and MUST pass on both PDKs.
        let equiv_sharing = [
            mos_row("upper", &["L1", "M1", "R1"], &[".", "."], "up"),
            tie.clone(),
            mos_row("lower", &["L2", "M2", "R2"], &["", ""], "down"),
        ];
        place(&given, &equiv_sharing, &[], None, &[], &[], &[], &pair_img)
            .unwrap_or_else(|e| panic!("{pdk}: equivalent diffusion images refused: {e:?}"));

        // 2. Refusal: different diffusion sharing (`L1 . M1 . R1` vs `L2 / M2 / R2`).
        let diff_sharing = [
            mos_row("upper", &["L1", "M1", "R1"], &[".", "."], "up"),
            tie.clone(),
            mos_row("lower", &["L2", "M2", "R2"], &["/", "/"], "down"),
        ];
        let err = place(&given, &diff_sharing, &[], None, &[], &[], &[], &pair_img).unwrap_err();
        assert!(
            format!("{err:?}").contains("not as drawn on")
                && format!("{err:?}").contains("turned top to bottom aren't"),
            "{pdk}: {err:?}"
        );

        // 3. Refusal: same `sd` side (`up` and `up`).
        let same_sd = [
            mos_row("upper", &["M1"], &[], "up"),
            tie.clone(),
            mos_row("lower", &["M2"], &[], "up"),
        ];
        let err = place(&given, &same_sd, &[], None, &[], &[], &[], &pair_img).unwrap_err();
        assert!(
            format!("{err:?}").contains("where their `sd` sides are opposite"),
            "{pdk}: {err:?}"
        );

        // 4. Refusal: differing finger counts under identical diffusion marks (`.`).
        let diff_fingers = [
            mos_row("upper", &["L1", "M1"], &["."], "up"),
            tie.clone(),
            mos_row("lower", &["L2W", "M2"], &["."], "down"),
        ];
        let err = place(&given, &diff_fingers, &[], None, &[], &[], &[], &pair_img).unwrap_err();
        assert!(
            format!("{err:?}").contains("not as drawn on")
                && format!("{err:?}").contains("turned top to bottom aren't"),
            "{pdk}: {err:?}"
        );

        // 5. Refusal: differing polarity (`NMOS` vs `PMOS`).
        let vdd_tap = Native::Cell(CellRow::Taps(Taps {
            name: "vdd_tap".into(),
            ..Taps::on("vdd")
        }));
        let diff_kind = [
            mos_row("upper", &["M1"], &[], "up"),
            tie.clone(),
            mos_row("lower", &["MP2"], &[], "down"),
            vdd_tap,
        ];
        let err = place(&given, &diff_kind, &[], None, &[], &[], &[], &pair_img).unwrap_err();
        assert!(
            format!("{err:?}").contains("so their rows can't be images"),
            "{pdk}: {err:?}"
        );

        // 6. Refusal: self-pairing (`a == b`) on a transistor row.
        let self_pair = [mos_row("upper", &["M1"], &[], "up"), tie];
        let err = place(
            &given,
            &self_pair,
            &[],
            None,
            &[],
            &[],
            &[],
            &[RowImage {
                a: 0,
                b: 0,
                across: false,
            }],
        )
        .unwrap_err();
        assert!(
            format!("{err:?}").contains("can't be its own top-to-bottom image"),
            "{pdk}: {err:?}"
        );
    }
}

/// A narrow `220 nm` flared NMOS row on `gf180mcuD` inside a guard ring near
/// the `20 um` tap-distance limit (`DF.13`/`DF.14`) uses its flared
/// `Row.active` height (`360 nm`, not the `220 nm` channel width) conservatively
/// for both guard-ring geometry and tap-distance checking.
#[test]
fn flared_row_in_guard_ring_near_tap_distance_limit_uses_flared_active_height() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let gf = tech("gf180mcuD");
    // 50 fingers (~43 um wide > 2 * 20 um) so the row's horizontal centre is
    // bounded vertically by the top/bottom ring bars rather than the side bars.
    let devices: Devices = [(
        "MN1".into(),
        Mosfet {
            d: "out".into(),
            g: "in".into(),
            s: "vss".into(),
            b: "vss".into(),
            cell: "nfet_03v3".into(),
            device_class: "core".into(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 220,
            length_nm: 280,
            fingers: 50,
            multiplier: 1,
            ..Default::default()
        },
    )]
    .into_iter()
    .collect();
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let given = Given {
        tech: &gf,
        least: LeastRows::default(),
        devices: &devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        grounds: &grounds,
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };
    let ring_tap = |name: &str| {
        Native::Cell(CellRow::Taps(Taps {
            name: name.into(),
            ring: "r".into(),
            around: String::new(),
            source: Some("ring.stk:1".into()),
            ..Taps::on("vss")
        }))
    };
    let nmos = Native::Cell(CellRow::Transistors(Transistors {
        name: "nmos".into(),
        left: vec!["MN1".into()],
        right: None,
        marks: Vec::new(),
        sd: Value::from("up"),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: Some("ring.stk:2".into()),
    }));

    // 1. Inside a guard ring just inside the 20 um tap-distance limit: places
    // cleanly, with flared active height 360 nm and tap-distance furthest point
    // within 20_000 nm.
    let ringed = [ring_tap("ring_top"), nmos.clone(), ring_tap("ring_bot")];
    let placed = place(
        &given,
        &ringed,
        &[StatedGap::Nm(18_000), StatedGap::Nm(18_000)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("flared 220 nm row inside guard ring near tap-distance limit places cleanly");
    let nmos_row = placed
        .rows
        .iter()
        .find(|r| r.name == "nmos")
        .expect("nmos row");
    assert_eq!(nmos_row.active.height(), 360);
    let td = nmos_row
        .tap_distance
        .as_ref()
        .expect("tap_distance recorded");
    assert_eq!(td.limit, 20_000);
    assert!(
        td.furthest.distance <= td.limit as f64,
        "expected tap distance <= 20_000 nm, got {}",
        td.furthest.distance
    );

    // 2. Single bottom tap whose gap puts `active.y0 + 220` within 20_000 nm
    // while the flared top `active.y0 + 360` exceeds 20_000 nm: verify the
    // measured tap distance uses the flared `active.y1` (`+360 nm`) conservatively
    // and refuses the over-limit placement.
    let single_tap = [
        nmos,
        Native::Cell(CellRow::Taps(Taps {
            name: "tie".into(),
            source: Some("ring.stk:3".into()),
            ..Taps::on("vss")
        })),
    ];
    let baseline = place(
        &given,
        &single_tap,
        &[StatedGap::Nm(1_000)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("baseline placement");
    let base_nmos = baseline.rows.iter().find(|r| r.name == "nmos").unwrap();
    let base_tie = baseline.rows.iter().find(|r| r.name == "tie").unwrap();
    let base_td = base_nmos.tap_distance.as_ref().unwrap();
    assert_eq!(base_nmos.active.height(), 360);
    assert_eq!(
        base_td.furthest.y, base_nmos.active.y1 as f64,
        "furthest tap-distance point must sit at flared active.y1"
    );
    // Shift gap so active.y1 - tie.active.y1 = 20_050 nm (> 20_000 nm), while
    // active.y0 + 220 - tie.active.y1 = 19_910 nm (< 20_000 nm).
    let base_span = base_nmos.active.y1 - base_tie.active.y1;
    let over_limit_gap = 1_000 + (20_050 - base_span);
    let err = place(
        &given,
        &single_tap,
        &[StatedGap::Nm(over_limit_gap)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .unwrap_err();
    assert!(
        format!("{err:?}").contains("20 um") || format!("{err:?}").contains("tap"),
        "expected conservative tap-distance refusal from flared active.y1: {err:?}"
    );
}

#[test]
fn native_place_reads_mos_classes_with_no_hardcoded_core_name() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};
    use pdk_rust_proto::ledare::{MosClassLayout, tap_distance};

    use crate::declarations::Transistors;
    use crate::fixtures::varied;

    let make_row_and_devices = |device_class: &str| {
        let mut devices = BTreeMap::new();
        devices.insert(
            "MN1".to_string(),
            Mosfet {
                d: "out".into(),
                g: "in".into(),
                s: "vss".into(),
                b: "vss".into(),
                cell: "nfet_03v3".into(),
                device_class: device_class.into(),
                polarity: Polarity::NMOS.into(),
                finger_width_nm: 1000,
                length_nm: 280,
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            },
        );
        let rows = [
            Native::Cell(CellRow::Transistors(Transistors {
                name: "nmos".into(),
                left: vec!["MN1".into()],
                right: None,
                marks: Vec::new(),
                sd: Value::from("up"),
                dummies: Value::Int(0),
                butted: Value::Bool(false),
                source: Some("cls.stk:1".into()),
            })),
            Native::Cell(CellRow::Taps(Taps {
                name: "tie".into(),
                source: Some("cls.stk:2".into()),
                ..Taps::on("vss")
            })),
        ];
        (devices, rows)
    };

    // 1. Descriptor whose unmarked class is named "thin" (no "core" in mos_classes)
    //    draws "thin" end-to-end and refuses "core" naming "thin".
    let renamed = varied("gf180mcuD", |pdk| {
        pdk.device_classes[0].name = "thin".into();
        pdk.layout.get_or_insert_default().mos_classes = vec![MosClassLayout {
            device_class: "thin".into(),
            ..Default::default()
        }];
        if let Some(tap_distance::Answer::Limits(limits)) = &mut pdk
            .signoff
            .get_or_insert_default()
            .tap_distance
            .get_or_insert_default()
            .answer
        {
            for rule in &mut limits.rules {
                if rule.device_class == "core" {
                    rule.device_class = "thin".into();
                }
            }
        }
    });
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let grounds: BTreeSet<String> = ["vss".to_string()].into();

    let (thin_devices, rows) = make_row_and_devices("thin");
    let given = Given {
        tech: &renamed,
        least: LeastRows::default(),
        devices: &thin_devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        matched: &empty_set,
        current: &[],
        single: &[],
        grounds: &grounds,
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };
    let placed = place(
        &given,
        &rows,
        &[StatedGap::AtLeast(0)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("descriptor with unmarked class 'thin' draws it");
    assert_eq!(placed.rows.len(), 2);

    // 2. Descriptor with no mos_classes entry draws none (even "core").
    let none = varied("gf180mcuD", |pdk| {
        pdk.layout.get_or_insert_default().mos_classes.clear();
    });
    let (core_devices, core_rows) = make_row_and_devices("core");
    let none_given = Given {
        tech: &none,
        devices: &core_devices,
        ..given
    };
    let err = place(
        &none_given,
        &core_rows,
        &[StatedGap::AtLeast(0)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .unwrap_err();
    match err {
        Failure::Problems { problems, .. } => {
            assert_eq!(problems.len(), 1);
            assert_eq!(
                problems[0].wrong,
                "MN1 is a core device, which gf180mcuD's layout rules give no layout"
            );
            assert_eq!(problems[0].valid, "its rows draw no MOSFET class");
        }
        other => panic!("expected Problems, got {other:?}"),
    }
}

/// Helper building `n` identical single-cell modules `tile_0..tile_{n-1}` and
/// instances `T0..T{n-1}` drawing `shapes` for `fill_exclusion_limit` tests.
fn fill_limit_cells(
    pdk_name: &str,
    shapes: &[(&str, Rect)],
    count: usize,
) -> (
    BTreeMap<String, circuit_rust_proto::ledare::Instance>,
    BTreeMap<String, cell_rust_proto::ledare::Library>,
    BTreeMap<String, circuit_rust_proto::ledare::Module>,
) {
    use buffa::MessageField;
    use cell_rust_proto::ledare as cell;
    use circuit_rust_proto::ledare as circuit;
    let mut instances = BTreeMap::new();
    let mut libraries = BTreeMap::new();
    let mut modules = BTreeMap::new();
    for k in 0..count {
        let inst = format!("T{k}");
        let modu = format!("tile_{k}");
        let cell_shapes = shapes
            .iter()
            .map(|(layer, r)| cell::Shape {
                layer: layer.to_string(),
                rect: MessageField::some(cell::Rect {
                    x0: r.x0,
                    y0: r.y0,
                    x1: r.x1,
                    y1: r.y1,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect();
        libraries.insert(
            modu.clone(),
            cell::Library {
                pdk: pdk_name.into(),
                top: modu.clone(),
                cells: vec![cell::Cell {
                    name: modu.clone(),
                    body: Some(cell::cell::Body::Geometry(Box::new(cell::Geometry {
                        shapes: cell_shapes,
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        modules.insert(
            modu.clone(),
            circuit::Module {
                name: modu.clone(),
                ..Default::default()
            },
        );
        instances.insert(
            inst.clone(),
            circuit::Instance {
                name: inst,
                module: modu,
                ..Default::default()
            },
        );
    }
    (instances, libraries, modules)
}

#[test]
fn oversized_exclude_fill_of_cells_in_one_row_is_refused_early() {
    // Two 100 x 100 um tiles (10,000 um^2 each, individually under GF180MCU's
    // DE.3 15,000 um^2 limit) grouped by one `exclude_fill` on a row of cells:
    // waiving DE.4 pulls them together and their merged NDMY exceeds 15,000
    // um^2, so `place` refuses immediately citing the `exclude_fill` source.
    let area = Rect::new(0, 0, 100_000, 100_000);
    let m3 = Rect::new(0, 0, 100_000, 100_000);
    let shapes: &[(&str, Rect)] = &[("ndmy", area), ("pmndmy", area), ("m3", m3)];
    let (instances, libraries, modules) = fill_limit_cells("gf180mcuD", shapes, 2);
    let row = Native::Instances(Instances {
        left: vec!["T0".into(), "T1".into()],
        right: None,
        name: Value::from("r1"),
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: None,
    });
    let groups = [FillGroup {
        instances: vec!["T0".into(), "T1".into()],
        rows: Vec::new(),
        source: Some("cdac.stk.star:500".into()),
    }];
    let empty_devices = Devices::default();
    let empty_grounds = BTreeSet::new();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let place_case = |tech: &Tech,
                      instances: &BTreeMap<String, circuit_rust_proto::ledare::Instance>,
                      libraries: &BTreeMap<String, cell_rust_proto::ledare::Library>,
                      modules: &BTreeMap<String, circuit_rust_proto::ledare::Module>,
                      fill_groups: &[FillGroup]| {
        let given = Given {
            tech,
            least: LeastRows::default(),
            devices: &empty_devices,
            grounds: &empty_grounds,
            resistors: &empty_res,
            capacitors: &empty_cap,
            diodes: &empty_dio,
            children: Children {
                instances,
                cells: libraries,
                differing: &empty_set,
                modules,
                subcells: &empty_sub,
                child_interfaces: None,
            },
            matched: &empty_set,
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &empty_untaken,
            uncontacted: &empty_uncontacted,
            script: false,
            rows: (0xde3, 1),
            fill_groups,
            units: &empty_units,
        };
        place(
            &given,
            std::slice::from_ref(&row),
            &[],
            None,
            &[],
            &[],
            &[],
            &[],
        )
    };

    let gf = tech("gf180mcuD");
    let err = place_case(&gf, &instances, &libraries, &modules, &groups).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal, got {err:?}");
    };
    assert!(
        words.starts_with(r#"cdac.stk.star:500: exclude_fill("r1") (cells T0, T1): ndmy at "#),
        "{words}"
    );
    assert!(
        words.contains("past the 15000 um^2 that DE.3 allows")
            && words.contains("leave the row ungrouped or split its cells across separate rows"),
        "{words}"
    );

    // Exact boundary: raise the limit to the exact bridged area -> passes;
    // 1 nm^2 lower -> refuses.
    let generous = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = 100_000_000_000;
    });
    let placed = place_case(&generous, &instances, &libraries, &modules, &groups)
        .expect("generous limit passes");
    let span = placed.rows[0].envelope;
    let exact_area = i64::try_from((span.x1 - span.x0) as i128 * (span.y1 - span.y0) as i128)
        .expect("area fits i64");
    let exact = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = exact_area;
    });
    place_case(&exact, &instances, &libraries, &modules, &groups).expect("exact limit passes");
    let one_under = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = exact_area - 1;
    });
    assert!(place_case(&one_under, &instances, &libraries, &modules, &groups).is_err());

    // Without `exclude_fill`, DE.4 keeps the two 10,000 um^2 tiles 20 um apart,
    // so they don't merge and placement passes.
    place_case(&gf, &instances, &libraries, &modules, &[]).expect("ungrouped tiles pass");

    // When another layer keeps the two grouped tiles' stated areas >= 20 um
    // apart, `bridges` draws no bridge, so `place` does not refuse.
    let wide_m3 = Rect::new(0, 0, 125_000, 100_000);
    let apart_shapes: &[(&str, Rect)] = &[("ndmy", area), ("pmndmy", area), ("m3", wide_m3)];
    let (apart_inst, apart_libs, apart_mods) = fill_limit_cells("gf180mcuD", apart_shapes, 2);
    place_case(&gf, &apart_inst, &apart_libs, &apart_mods, &groups)
        .expect("unbridged tiles >= 20 um apart pass");

    // On sky130A (no `fill_exclusion_limit`), oversized groups pass.
    let sky = tech("sky130A");
    let sky_stated = sky.pdk().layout.stated_fill_exclusions[0].as_str();
    let sky_shapes: &[(&str, Rect)] = &[(sky_stated, area), ("m3", m3)];
    let (sky_inst, sky_libs, sky_mods) = fill_limit_cells("sky130A", sky_shapes, 2);
    place_case(&sky, &sky_inst, &sky_libs, &sky_mods, &groups)
        .expect("sky130A has no fill_exclusion_limit");
}

#[test]
fn oversized_exclude_fill_across_two_cell_rows_checks_pinned_and_defers_free() {
    let area = Rect::new(0, 0, 100_000, 100_000);
    let shapes: &[(&str, Rect)] = &[("ndmy", area), ("pmndmy", area), ("m3", area)];
    let (instances, libraries, modules) = fill_limit_cells("gf180mcuD", shapes, 2);
    let rows = [
        Native::Instances(Instances {
            left: vec!["T0".into()],
            right: None,
            name: Value::from("r0"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
        Native::Instances(Instances {
            left: vec!["T1".into()],
            right: None,
            name: Value::from("r1"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
    ];
    let groups = [FillGroup {
        instances: vec!["T0".into(), "T1".into()],
        rows: Vec::new(),
        source: Some("tiled.stk.star:40".into()),
    }];
    let gf = tech("gf180mcuD");
    let empty_devices = Devices::default();
    let empty_grounds = BTreeSet::new();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let given = Given {
        tech: &gf,
        least: LeastRows::default(),
        devices: &empty_devices,
        grounds: &empty_grounds,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        children: Children {
            instances: &instances,
            cells: &libraries,
            differing: &empty_set,
            modules: &modules,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        script: false,
        rows: (0xde3, 2),
        fill_groups: &groups,
        units: &empty_units,
    };

    // Pinned 10 um gap (< 20 um): cross-row bridge is guaranteed -> refused early.
    let err = place(
        &given,
        &rows,
        &[StatedGap::Nm(10_000)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal, got {err:?}");
    };
    assert!(
        words
            .starts_with(r#"tiled.stk.star:40: exclude_fill("r0", "r1") (cells T0, T1): ndmy at "#)
            && words.contains("DE.3")
            && words.contains(
                "split the exclusion across smaller groups of rows or leave rows ungrouped"
            ),
        "{words}"
    );

    // Pinned 24 um gap (>= 20 um): no bridge formed -> passes.
    place(
        &given,
        &rows,
        &[StatedGap::Nm(24_000)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("pinned 24 um gap forms no bridge");

    // Free gap (`AtLeast(0)`): lowering might widen past 20 um -> deferred to `finish`.
    place(
        &given,
        &rows,
        &[StatedGap::AtLeast(0)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("free gap deferred to finish");

    // Multi-row statement where a single row alone exceeds DE.3: refuses naming
    // the offending row and using the single-row remedy rather than advising to
    // split the statement across rows (which would leave that row oversized).
    let (three_inst, three_libs, three_mods) = fill_limit_cells("gf180mcuD", shapes, 3);
    let uneven_rows = [
        Native::Instances(Instances {
            left: vec!["T0".into()],
            right: None,
            name: Value::from("r0"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
        Native::Instances(Instances {
            left: vec!["T1".into(), "T2".into()],
            right: None,
            name: Value::from("r1"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
    ];
    let uneven_groups = [FillGroup {
        instances: vec!["T0".into(), "T1".into(), "T2".into()],
        rows: Vec::new(),
        source: Some("tiled.stk.star:45".into()),
    }];
    let uneven_given = Given {
        children: Children {
            instances: &three_inst,
            cells: &three_libs,
            differing: &empty_set,
            modules: &three_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &uneven_groups,
        ..given
    };
    let err = place(
        &uneven_given,
        &uneven_rows,
        &[StatedGap::AtLeast(0)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal for single oversized row in multi-row group, got {err:?}");
    };
    assert!(
        words.starts_with(
            r#"tiled.stk.star:45: exclude_fill("r0", "r1") (row r1: cells T1, T2): ndmy at "#
        ) && words.contains("DE.3")
            && words.contains("leave the row ungrouped or split its cells across separate rows"),
        "{words}"
    );
}

#[test]
fn oversized_exclude_fill_of_passive_rows_is_refused_early_and_skipped_on_replay() {
    use crate::declarations::{CapacitorUnits, unit_places};
    let gf = tech("gf180mcuD");
    let cell = gf.pdk().layout.capacitors[0].cell.clone();
    let mut capacitors = BTreeMap::new();
    capacitors.insert(
        "C1".to_string(),
        Capacitor {
            a: "top".into(),
            b: "bot".into(),
            cell,
            width: 10_000,
            length: 10_000,
            multiplier: 2,
        },
    );
    let (places, right) = unit_places("C1").expect("unit places");
    let rows = [
        Native::CapacitorUnits(CapacitorUnits {
            places: places.clone(),
            right: right.clone(),
            name: Value::from("r0"),
            legs: Value::from("down"),
            turned: Vec::new(),
            source: None,
        }),
        Native::CapacitorUnits(CapacitorUnits {
            places,
            right,
            name: Value::from("r1"),
            legs: Value::from("down"),
            turned: Vec::new(),
            source: None,
        }),
    ];
    let groups = [FillGroup {
        instances: Vec::new(),
        rows: vec!["r0".into(), "r1".into()],
        source: Some("array.stk.star:12".into()),
    }];
    let empty_devices = Devices::default();
    let empty_grounds = BTreeSet::new();
    let empty_res = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let empty_units = BTreeMap::new();
    let place_case = |tech: &Tech,
                      fill_groups: &[FillGroup],
                      gaps: &[StatedGap],
                      stated: Option<&[StatedGap]>| {
        let given = Given {
            tech,
            least: LeastRows::default(),
            devices: &empty_devices,
            grounds: &empty_grounds,
            resistors: &empty_res,
            capacitors: &capacitors,
            diodes: &empty_dio,
            children: Children {
                instances: &empty_inst,
                cells: &empty_cells,
                differing: &empty_set,
                modules: &empty_mods,
                subcells: &empty_sub,
                child_interfaces: None,
            },
            matched: &empty_set,
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &empty_untaken,
            uncontacted: &empty_uncontacted,
            script: false,
            rows: (0xde3, 3),
            fill_groups,
            units: &empty_units,
        };
        place(&given, &rows, gaps, stated, &[], &[], &[], &[])
    };

    // Measure the exact combined bounding box area under GF180MCU's normal limit.
    let baseline =
        place_case(&gf, &groups, &[StatedGap::AtLeast(0)], None).expect("baseline passes");
    let bound = Rect::bounding(
        baseline
            .owners
            .entries
            .iter()
            .filter(|(_, owner)| owner == "r0" || owner == "r1")
            .map(|(s, _)| s.rect),
    )
    .expect("passive rows have shapes");
    let box_area =
        i64::try_from((bound.x1 - bound.x0) as i128 * (bound.y1 - bound.y0) as i128).unwrap();

    // Exact limit passes; 1 nm^2 lower refuses at initial placement citing source.
    let exact = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = box_area;
    });
    place_case(&exact, &groups, &[StatedGap::AtLeast(0)], None).expect("exact limit passes");

    let tight = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = box_area - 1;
    });
    let err = place_case(&tight, &groups, &[StatedGap::AtLeast(0)], None).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal, got {err:?}");
    };
    assert!(
        words.starts_with(r#"array.stk.star:12: exclude_fill("r0", "r1"): ndmy at "#)
            && words.contains("DE.3")
            && words.contains(
                "split the exclusion across smaller groups of rows or leave rows ungrouped"
            ),
        "{words}"
    );

    // A single oversized passive row reports the single-row remedy.
    let single_row = [FillGroup {
        instances: Vec::new(),
        rows: vec!["r0".into()],
        source: Some("array.stk.star:15".into()),
    }];
    let row0_bound = Rect::bounding(
        baseline
            .owners
            .entries
            .iter()
            .filter(|(_, owner)| owner == "r0")
            .map(|(s, _)| s.rect),
    )
    .expect("r0 has shapes");
    let row0_area = i64::try_from(
        (row0_bound.x1 - row0_bound.x0) as i128 * (row0_bound.y1 - row0_bound.y0) as i128,
    )
    .unwrap();
    let tight_single = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = row0_area - 1;
    });
    let err = place_case(&tight_single, &single_row, &[StatedGap::AtLeast(0)], None).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal, got {err:?}");
    };
    assert!(
        words.starts_with(r#"array.stk.star:15: exclude_fill("r0"): ndmy at "#)
            && words.contains("DE.3")
            && words.contains("leave the row ungrouped or split it into smaller rows"),
        "{words}"
    );

    // Splitting into two separate statements passes when each row is under `box_area - 1`.
    let split = [
        FillGroup {
            instances: Vec::new(),
            rows: vec!["r0".into()],
            source: Some("array.stk.star:12".into()),
        },
        FillGroup {
            instances: Vec::new(),
            rows: vec!["r1".into()],
            source: Some("array.stk.star:13".into()),
        },
    ];
    place_case(&tight, &split, &[StatedGap::AtLeast(0)], None).expect("split groups pass");

    // Replay (`stated = Some(...)`) skips the early check so `finish` handles
    // gaps widened by lowering.
    place_case(
        &exact,
        &groups,
        &[StatedGap::Nm(50_000)],
        Some(&[StatedGap::AtLeast(0)]),
    )
    .expect("replay defers widened-gap DE.3 check to finish");
}

#[test]
fn passive_exclude_fill_defers_across_tradable_beyond_gap_and_refuses_when_pinned() {
    // Regression for gap trading under `Rows.beyond`: an ungrouped capacitor
    // (`c_bot`) below two thin resistor rows (`res1`, `res2`) and an upper
    // capacitor (`c_top`).
    // - With free gaps and `exclude_fill("c_top", "res1")`, bottom-up stacking
    //   folds DE.4's 20 um space between `c_bot` and `c_top` into the top gap,
    //   inflating `{c_top, res1}`'s initial bounding box. Because lowering may
    //   trade that slack downward, `place` must defer rather than falsely refuse.
    // - With `res1`–`res2` pinned at 2 um and outer gaps free, the `beyond`
    //   bound between `c_top` and `c_bot` stays active across all three gaps
    //   (including the pinned middle gap), so `exclude_fill("res1", "res2")`
    //   exercises the pinned exception under an active bound and refuses early.
    let gf = tech("gf180mcuD");
    let cap_cell = gf.pdk().layout.capacitors[0].cell.clone();
    let res_rules = &gf.pdk().layout.resistors[0];
    let res_class = gf
        .pdk()
        .resistor_classes
        .iter()
        .find(|c| c.cell == res_rules.cell)
        .expect("resistor class");
    let res_width = if res_class.fixed_width_nm != 0 {
        res_class.fixed_width_nm
    } else {
        res_class.min_width_nm
    };
    let mut resistors = BTreeMap::new();
    for name in ["R1", "R2"] {
        resistors.insert(
            name.to_string(),
            Resistor {
                a: "a".into(),
                b: "b".into(),
                body: "vss".into(),
                cell: res_rules.cell.clone(),
                width: res_width,
                length: res_class.min_length_nm.max(2_000),
                multiplier: 1,
            },
        );
    }
    let mut capacitors = BTreeMap::new();
    for name in ["C1", "C2"] {
        capacitors.insert(
            name.to_string(),
            Capacitor {
                a: "top".into(),
                b: "bot".into(),
                cell: cap_cell.clone(),
                width: 10_000,
                length: 10_000,
                multiplier: 1,
            },
        );
    }
    let rows = [
        Native::Capacitors(Capacitors {
            names: vec!["C1".into()],
            name: Value::from("c_top"),
            contacts: Value::from("left"),
            turned: Vec::new(),
            source: None,
        }),
        Native::Resistors(Resistors {
            left: vec!["R1".into()],
            right: None,
            name: Value::from("res1"),
            tap: Value::None,
            flipped: Value::Tuple(Vec::new()),
            flipped_names: Vec::new(),
            turned: vec![("R1".into(), 90)],
            source: None,
        }),
        Native::Resistors(Resistors {
            left: vec!["R2".into()],
            right: None,
            name: Value::from("res2"),
            tap: Value::None,
            flipped: Value::Tuple(Vec::new()),
            flipped_names: Vec::new(),
            turned: vec![("R2".into(), 90)],
            source: None,
        }),
        Native::Capacitors(Capacitors {
            names: vec!["C2".into()],
            name: Value::from("c_bot"),
            contacts: Value::from("left"),
            turned: Vec::new(),
            source: None,
        }),
    ];
    let empty_devices = Devices::default();
    let empty_grounds = BTreeSet::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let empty_units = BTreeMap::new();
    let place_case = |tech: &Tech, fill_groups: &[FillGroup], gaps: &[StatedGap]| {
        let given = Given {
            tech,
            least: LeastRows::default(),
            devices: &empty_devices,
            grounds: &empty_grounds,
            resistors: &resistors,
            capacitors: &capacitors,
            diodes: &empty_dio,
            children: Children {
                instances: &empty_inst,
                cells: &empty_cells,
                differing: &empty_set,
                modules: &empty_mods,
                subcells: &empty_sub,
                child_interfaces: None,
            },
            matched: &empty_set,
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &empty_untaken,
            uncontacted: &empty_uncontacted,
            script: false,
            rows: (0xde3, 4),
            fill_groups,
            units: &empty_units,
        };
        place(&given, &rows, gaps, None, &[], &[], &[], &[])
    };
    let box_area = |placed: &Placement, names: &[&str]| {
        let b = Rect::bounding(
            placed
                .owners
                .entries
                .iter()
                .filter(|(_, owner)| names.contains(&owner.as_str()))
                .map(|(s, _)| s.rect),
        )
        .expect("named rows have shapes");
        i64::try_from((b.x1 - b.x0) as i128 * (b.y1 - b.y0) as i128).unwrap()
    };

    // Free gaps covered by `beyond`: lowering may shrink the gap between
    // `c_top` and `res1`, so `place` must defer rather than falsely refuse.
    let free_groups = [FillGroup {
        instances: Vec::new(),
        rows: vec!["c_top".into(), "res1".into()],
        source: Some("trade.stk.star:20".into()),
    }];
    let free_gaps = [
        StatedGap::AtLeast(0),
        StatedGap::AtLeast(0),
        StatedGap::AtLeast(0),
    ];
    let baseline = place_case(&gf, &free_groups, &free_gaps).expect("baseline passes");
    assert!(
        baseline
            .beyond
            .iter()
            .any(|b| b.upper == "c_top" && b.lower == "c_bot"),
        "expected a beyond bound between c_top and c_bot, got {:?}",
        baseline.beyond
    );
    let initial_box_area = box_area(&baseline, &["c_top", "res1"]);
    let free_single_max = box_area(&baseline, &["c_top"]).max(box_area(&baseline, &["res1"]));
    assert!(
        initial_box_area > free_single_max,
        "expected combined box ({initial_box_area}) > single row ({free_single_max})"
    );
    let limit_free = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = initial_box_area - 1;
    });
    place_case(&limit_free, &free_groups, &free_gaps)
        .expect("tradable beyond gap deferred to finish");

    // Pinned middle gap (`res1`–`res2`) inside an active `beyond` bound:
    // `beyond` stays active across all three gaps, yet the pinned gap cannot
    // shrink, so `exclude_fill("res1", "res2")` is a sound lower bound and
    // refuses early.
    let pinned_groups = [FillGroup {
        instances: Vec::new(),
        rows: vec!["res1".into(), "res2".into()],
        source: Some("trade.stk.star:25".into()),
    }];
    let pinned_gaps = [
        StatedGap::AtLeast(0),
        StatedGap::Nm(2_000),
        StatedGap::AtLeast(0),
    ];
    let pinned_baseline =
        place_case(&gf, &pinned_groups, &pinned_gaps).expect("pinned baseline passes");
    // Passive contacts carry device and base terminal (stripping `.k` on
    // capacitor_units), while body rails leave both empty.
    let res1 = pinned_baseline
        .rows
        .iter()
        .find(|r| r.name == "res1")
        .expect("res1");
    assert_eq!(
        res1.contacts
            .iter()
            .map(|c| (c.device.as_str(), c.terminal.as_str()))
            .collect::<Vec<_>>(),
        [("R1", "a"), ("R1", "b")]
    );
    let rail = res1.rail.as_ref().expect("res1 rail");
    assert_eq!((rail.device.as_str(), rail.terminal.as_str()), ("", ""));
    let c_top = pinned_baseline
        .rows
        .iter()
        .find(|r| r.name == "c_top")
        .expect("c_top");
    assert!(
        c_top
            .contacts
            .iter()
            .all(|c| c.device == "C1" && (c.terminal == "a" || c.terminal == "b")),
        "expected base terminal names on capacitor_units, got {:?}",
        c_top
            .contacts
            .iter()
            .map(|c| (&c.name, &c.device, &c.terminal))
            .collect::<Vec<_>>()
    );
    assert!(
        pinned_baseline
            .beyond
            .iter()
            .any(|b| b.upper == "c_top" && b.lower == "c_bot"),
        "expected beyond bound to stay active across pinned middle gap, got {:?}",
        pinned_baseline.beyond
    );
    let pinned_box_area = box_area(&pinned_baseline, &["res1", "res2"]);
    let pinned_single_max =
        box_area(&pinned_baseline, &["res1"]).max(box_area(&pinned_baseline, &["res2"]));
    assert!(
        pinned_box_area > pinned_single_max,
        "expected pinned combined box ({pinned_box_area}) > single row ({pinned_single_max})"
    );
    let limit_pinned = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = pinned_box_area - 1;
    });
    let err = place_case(&limit_pinned, &pinned_groups, &pinned_gaps).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal when middle gap is pinned under active beyond, got {err:?}");
    };
    assert!(
        words.starts_with(r#"trade.stk.star:25: exclude_fill("res1", "res2"): ndmy at "#)
            && words.contains("DE.3"),
        "{words}"
    );
}
