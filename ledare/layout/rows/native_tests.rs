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
    //! contacts, its bound by layer, its cells' shapes on the layers that
    //! they leave open as objects, its placements, none of its cells'
    //! shapes among the rows', and its place among the rows, outside wells.

    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::declarations::Transistors;
    use crate::declarations::{Half, Pins};
    use crate::fixtures::{cell_modules, descriptor, inverter, libraries};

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
        let tech = tech(pdk);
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
            },
            matched: &BTreeSet::new(),
            current: &[],
            single: &[],
            rows: (0xce11, PLACED.fetch_add(1, Ordering::Relaxed)),
            fill_groups: &[],
        };
        place(&given)
    }

    /// `rows` placed on `pdk` as one frame ([`given`]).
    fn placed(pdk: &str, rows: &[Native]) -> Placing<Placement> {
        given(pdk, |given| super::place(given, rows, &[], None, &[], &[]))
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
            super::place(given, &rows, &[StatedGap::Nm(-1)], None, &[], &[])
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
                    |given| super::place(given, &rows, &[gap], None, &[], &[]),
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
            |given| super::place(given, &unturned, &[StatedGap::Nm(0)], None, &[], &[]),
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
                    |given| super::place(given, &rows, gaps, stated, &[], &[]),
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
            // Its bound is its cells' box, standing for what they fill.
            assert_eq!(found.objects.get("row.stages"), Some(&row.envelope));
            assert_eq!(row.active, row.envelope);
            let layers = found.object_layers.get("row.stages").expect("its layers");
            assert!(layers.iter().any(|l| l == "m2"), "{pdk}");
            assert!(!layers.iter().any(|l| l == "m3" || l == "m4"), "{pdk}");
            // Its cells' shapes on m3, which they leave open, are objects of
            // the layout's nets, or of a cell's own net's path.
            let metal: Vec<(&str, &str)> = row
                .metal
                .iter()
                .map(|(o, n)| (o.as_str(), n.as_str()))
                .collect();
            assert_eq!(
                metal,
                [
                    ("metal.stages.X1.0", "X1/n"),
                    ("metal.stages.X1.1", "mid"),
                    ("metal.stages.X2.0", "X2/n"),
                    ("metal.stages.X2.1", "out"),
                ]
            );
            for (object, _) in &row.metal {
                assert_eq!(
                    found.object_layers.get(object),
                    Some(&vec!["m3".to_string()])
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
    fn a_row_whose_cells_leave_every_layer_open_has_a_bound_of_no_layer() {
        let sky = tech("sky130A");
        let every: Vec<String> = sky.conducting().map(str::to_string).collect();
        let found = given_changed(
            "sky130A",
            "top",
            |libraries| {
                let unit = libraries.get_mut("unit").expect("unit's cells");
                let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) =
                    unit.cells[0].body.as_mut()
                else {
                    panic!("unit's geometry");
                };
                geometry.open_layers[0].layers = every.clone();
            },
            |given| super::place(given, &[cells_row(&["X1", "X2"])], &[], None, &[], &[]),
        )
        .expect("placed");
        // The bound stays, its box the cells', standing for no layer, which
        // its empty layers can't say alone; every cut between open layers
        // is open, and a cell's shape on one an object of its own.
        assert_eq!(
            found.objects.get("row.stages"),
            Some(&found.rows[0].envelope)
        );
        assert_eq!(found.object_layers.get("row.stages"), Some(&Vec::new()));
        assert_eq!(found.no_layers, ["row.stages".to_string()].into());
        assert!(found.rows[0].metal.len() > 4);
    }

    #[test]
    fn an_instance_is_placed_once_and_frames_side_by_side_place_none() {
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
        let frame = |name: &str, rows: Vec<Native>| {
            Some(Frame {
                name: name.to_string(),
                rows,
                gaps: Vec::new(),
            })
        };
        let found = given("sky130A", |given| {
            place_frames(
                given,
                &[
                    frame("left", vec![cells_row(&["X1"])]),
                    frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                ],
                &[],
                &Value::from("top"),
                &[],
                None,
                None,
                &[],
            )
        });
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("frames side by side with a row of cells are refused");
        };
        assert!(
            words.starts_with("place_frames: frame 'left' holds a row of cells"),
            "{words}"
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
            super::place(given, rows, gaps, None, &[], meets)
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
            },
            b: Pins {
                row: b.to_string(),
                half: Half::Whole,
                net: "vss".to_string(),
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
                    super::place(given, rows, &gaps, None, &[], meets)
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
        // Frames side by side, which place no rows of cells, place no meet.
        let found = given_in("sky130A", "dac", |given| {
            place_frames(
                given,
                &[
                    Some(Frame {
                        name: "left".to_string(),
                        rows: vec![tap("ground", "vss"), mos("nmos", "MN", "up")],
                        gaps: Vec::new(),
                    }),
                    Some(Frame {
                        name: "right".to_string(),
                        rows: vec![tap("tie", "vss"), mos("other", "MN", "up")],
                        gaps: Vec::new(),
                    }),
                ],
                &[],
                &Value::from("top"),
                &[],
                None,
                None,
                &dac_meets(),
            )
        });
        let Err(Failure::Error(Error::Rows(words))) = found else {
            panic!("frames side by side with a meet are refused: {found:?}");
        };
        assert!(
            words.starts_with(&format!(
                "{opening}frames side by side don't place a meet yet"
            )),
            "{words}"
        );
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
            },
            matched: &BTreeSet::new(),
            current: &[],
            single: &[],
            rows: (0xd10de, rows.len() as u64),
            fill_groups: &[],
        };
        super::place(&given, rows, &[], None, &[], &[])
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
