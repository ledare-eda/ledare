//! What the Python tests, which test the assembly through rows/native.py,
//! don't reach: a tap row's rail on a matched group's net, which
//! native_test once called by its private name, a reach's words and rows
//! where two tap rows hold a row alike (their hold is taps_tests.rs's), and
//! the integer square root that a step's space reads.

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
    /// fixtures' cells and modules, and an inverter's MOSFETs, MP and MN.
    fn given<T>(pdk: &str, place: impl FnOnce(&Given<'_>) -> T) -> T {
        given_changed(pdk, |_| {}, place)
    }

    /// [`given`]'s, the fixtures' cells changed by `change`.
    fn given_changed<T>(
        pdk: &str,
        change: impl FnOnce(&mut BTreeMap<String, cell_rust_proto::ledare::Library>),
        place: impl FnOnce(&Given<'_>) -> T,
    ) -> T {
        let tech = tech(pdk);
        let modules = cell_modules();
        let instances: BTreeMap<String, circuit_rust_proto::ledare::Instance> =
            match &modules["top"].body {
                Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) => netlist
                    .instances
                    .iter()
                    .map(|i| (i.name.clone(), i.clone()))
                    .collect(),
                _ => panic!("top has a netlist"),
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
            children: Children {
                instances: &instances,
                cells: &libraries,
                differing: &BTreeSet::new(),
                modules: &modules,
            },
            matched: &BTreeSet::new(),
            current: &[],
            single: &[],
            rows: (0xce11, PLACED.fetch_add(1, Ordering::Relaxed)),
        };
        place(&given)
    }

    /// `rows` placed on `pdk` as one frame ([`given`]).
    fn placed(pdk: &str, rows: &[Native]) -> Placing<Placement> {
        given(pdk, |given| super::place(given, rows, &[], None, &[]))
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
            |libraries| {
                let unit = libraries.get_mut("unit").expect("unit's cells");
                let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) =
                    unit.cells[0].body.as_mut()
                else {
                    panic!("unit's geometry");
                };
                geometry.open_layers[0].layers = every.clone();
            },
            |given| super::place(given, &[cells_row(&["X1", "X2"])], &[], None, &[]),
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
}
