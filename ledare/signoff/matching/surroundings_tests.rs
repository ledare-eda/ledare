// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The surroundings of a placed block against every shape of its tree: each
//! instance's interference as the proposal's trigger table states it of the
//! shapes outside it, and the conductors, wells and devices around a
//! placement as `Tree::flat` gives them, on seeded hierarchies; and on
//! drawn cells, siblings turned and mirrored, a sibling of a dummy alone,
//! the edges of the box and of the wells' reach, each kind of layer, and
//! ports joined by the top's netlist.

use super::*;
use crate::bounds::tests::{
    SEEDED_LAYERS, Seeded, cell_of, placement, read, reference, seeded_tree, shape, tree_of,
};
use cell_rust_proto::ledare::{Geometry, Shape};
use circuit_rust_proto::ledare::{Connection, Device, Instance, Netlist, Package, device};
use pdk_rust_proto::ledare::{CapacitorLayout, Cut, ResistorLayout};

/// The layers of the tests' resistors' bodies, capacitors' top plates and
/// cuts to diffusion and above it.
const RESISTOR: &str = "res";
const CONTACT: &str = "contact";
const VIA: &str = "via1";

/// Layout rules of a resistor of body `res`, a capacitor of top plate
/// `capm` and cuts to diffusion and poly (`contact`) and to `m1` (`via1`).
fn rules() -> LayoutRules {
    LayoutRules {
        cuts: vec![
            Cut {
                name: CONTACT.to_string(),
                below: vec![DIFFUSION.to_string(), POLY.to_string()],
                above: "m1".to_string(),
                ..Default::default()
            },
            Cut {
                name: VIA.to_string(),
                below: vec!["m1".to_string()],
                above: "m2".to_string(),
                ..Default::default()
            },
        ],
        resistors: vec![ResistorLayout {
            head: POLY.to_string(),
            body: RESISTOR.to_string(),
            ..Default::default()
        }],
        capacitors: vec![CapacitorLayout {
            plate: "capm".to_string(),
            bottom: "m3".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// No modules: no instance's ports are joined.
fn no_modules() -> HashMap<&'static str, &'static Module> {
    HashMap::new()
}

/// The interference of the top's instance at `instance` of `reference`'s
/// shapes, as the trigger table states it: of those of no placement at or
/// below the instance, against the box of those that are.
fn expected(tree: &Tree, reference: &[(Vec<usize>, Flat)], instance: usize) -> Interference {
    let inside = |place: &Vec<usize>| place.first() == Some(&instance);
    let Some(placed) = Rect::bounding(
        (reference.iter())
            .filter(|(place, _)| inside(place))
            .map(|(_, flat)| flat.rect),
    ) else {
        return Interference::default();
    };
    let outside: Vec<(&str, Rect)> = (reference.iter())
        .filter(|(place, _)| !inside(place))
        .map(|(_, flat)| (flat.message(tree).layer.as_str(), flat.rect))
        .collect();
    let any = |layers: &[&str], reads: &dyn Fn(&Rect) -> bool| {
        (outside.iter()).any(|(layer, rect)| layers.contains(layer) && reads(rect))
    };
    let overlaps = |rect: &Rect| rect.overlaps(&placed);
    let meets = |rect: &Rect| rect.meets(&placed);
    let reach = WELL_REACH_NM;
    let halo = Rect::new(
        placed.x0 - reach,
        placed.y0 - reach,
        placed.x1 + reach,
        placed.y1 + reach,
    );
    let conductors: Vec<&str> = METALS.iter().chain(&UNDER_METALS).copied().collect();
    Interference {
        metal_layers: (METALS.iter().copied())
            .filter(|metal| any(&[*metal], &overlaps))
            .collect(),
        under: any(&conductors, &overlaps),
        aliased: false,
        nwell_halo: any(&[NWELL], &|rect: &Rect| rect.meets(&halo)),
        device_overlap: any(&[DIFFUSION, POLY, RESISTOR, "capm"], &meets),
        active: any(&[DIFFUSION, POLY, CONTACT], &meets),
    }
}

/// Each instance's interference on seeded hierarchies is the trigger
/// table's of the shapes outside it, each fact found both so and not; and
/// the conductors, wells and devices around each placement, at every
/// depth, are those that `Tree::flat` gives there.
#[test]
fn an_instances_interference_is_that_of_the_shapes_outside_it() {
    let modules = no_modules();
    let rules = rules();
    // How often each fact was found so, and not.
    let mut seen = [[0usize; 2]; 6];
    for seed in 0..80 {
        let tree = seeded_tree(seed, seed % 7 == 0);
        let reference = reference(&tree);
        let surroundings = Surroundings::new(&tree, &modules, &rules).expect("surroundings");
        for instance in 0..tree.cells()[0].instances.len() {
            let found = surroundings.of(instance);
            assert_eq!(
                found,
                expected(&tree, &reference, instance),
                "seed {seed}, X{instance}"
            );
            let facts = [
                !found.metal_layers.is_empty(),
                found.under,
                found.nwell_halo,
                found.device_overlap,
                found.active,
                surroundings.bounds().placed(instance).is_some(),
            ];
            for (count, fact) in seen.iter_mut().zip(facts) {
                count[usize::from(fact)] += 1;
            }
        }
        let mut places: Vec<Vec<usize>> = reference.iter().map(|(p, _)| p.clone()).collect();
        places.dedup();
        let mut rng = Seeded(seed + 7);
        for place in places.iter().filter(|p| !p.is_empty()) {
            let (x0, y0, x1, y1) = rng.rect(60_000, 40_000);
            let region = Rect::new(x0, y0, x1, y1);
            let words = format!("seed {seed}, {place:?}");
            let conductors: Vec<&str> = METALS.iter().chain(&UNDER_METALS).copied().collect();
            let flats = |found: Vec<&(Vec<usize>, Flat)>| -> Vec<Flat> {
                found.into_iter().map(|(_, flat)| flat.clone()).collect()
            };
            let out = Some(place.as_slice());
            assert_eq!(
                surroundings.conductors(region, place),
                flats(read(&tree, &reference, region, true, &conductors, out)),
                "{words}"
            );
            assert_eq!(
                surroundings.wells(place),
                flats(read(&tree, &reference, EVERYWHERE, false, &[NWELL], out)),
                "{words}"
            );
            let devices = read(
                &tree,
                &reference,
                region,
                false,
                &[DIFFUSION, POLY, RESISTOR, "capm"],
                out,
            );
            let mut cells: Vec<(Vec<usize>, u64)> = (devices.iter())
                .map(|(place, flat)| (place.clone(), flat.serial))
                .collect();
            cells.dedup();
            let found: Vec<(Vec<usize>, u64)> = (surroundings.devices(region, place).into_iter())
                .map(|cell| (cell.place, cell.serial))
                .collect();
            assert_eq!(found, cells, "{words}");
            // Over a region, a group's array: the metal layers and any
            // conductor of all but the placement.
            let metal_layers: Vec<&str> = (METALS.iter().copied())
                .filter(|metal| !read(&tree, &reference, region, true, &[*metal], out).is_empty())
                .collect();
            let under = !read(&tree, &reference, region, true, &conductors, out).is_empty();
            assert_eq!(
                surroundings.over(region, place),
                (metal_layers, under),
                "{words}"
            );
        }
        // Every conductor that meets a region, the placements' own too, and
        // every n-well.
        let (x0, y0, x1, y1) = Seeded(seed + 11).rect(60_000, 40_000);
        let region = Rect::new(x0, y0, x1, y1);
        let conductors: Vec<&str> = METALS.iter().chain(&UNDER_METALS).copied().collect();
        let flats = |found: Vec<&(Vec<usize>, Flat)>| -> Vec<Flat> {
            found.into_iter().map(|(_, flat)| flat.clone()).collect()
        };
        assert_eq!(
            surroundings.conductors_at(region),
            flats(read(&tree, &reference, region, false, &conductors, None)),
            "seed {seed}"
        );
        assert_eq!(
            surroundings.every_well(),
            flats(read(&tree, &reference, EVERYWHERE, false, &[NWELL], None)),
            "seed {seed}"
        );
    }
    for (fact, [not, so]) in seen.iter().enumerate() {
        assert!(
            *not > 0 && *so > 0,
            "fact {fact} found {so} times and not {not}"
        );
    }
    // The seeded layers hold each of the facts' layers.
    for layer in [
        NWELL, DIFFUSION, POLY, RESISTOR, CONTACT, "capm", "m1", "tap",
    ] {
        assert!(SEEDED_LAYERS.contains(&layer), "{layer}");
    }
}

/// The amplifier's cell: an n-well around a channel, its source and drain,
/// its gate and a strap of `m1`; its box is the n-well's,
/// (-1000, -1000)-(5000, 9000).
fn amplifier() -> Vec<Shape> {
    vec![
        shape(NWELL, "", -1_000, -1_000, 5_000, 9_000),
        shape(DIFFUSION, "s", 0, 0, 1_000, 1_000),
        shape(DIFFUSION, "", 1_000, 0, 1_500, 1_000),
        shape(DIFFUSION, "d", 1_500, 0, 2_500, 1_000),
        shape(POLY, "g", 1_000, -500, 1_500, 1_500),
        shape("m1", "s", 0, 2_000, 4_000, 3_000),
    ]
}

/// The top `top` of `shapes` placing the amplifier as `X1` where it is,
/// and the cells `others` as its `placements`.
fn amplifier_and(
    shapes: Vec<Shape>,
    placements: Vec<cell_rust_proto::ledare::Placement>,
    others: Vec<cell_rust_proto::ledare::Cell>,
) -> Tree {
    let mut cells = vec![cell_of("amp", amplifier(), vec![], Geometry::default())];
    cells.extend(others);
    let mut all = vec![placement("X1", "amp", 0, 0, 0, false)];
    all.extend(placements);
    cells.push(cell_of("top", shapes, all, Geometry::default()));
    tree_of(cells, "top")
}

fn interference_of_x1(tree: &Tree) -> Interference {
    let modules = no_modules();
    Surroundings::new(tree, &modules, &rules())
        .expect("surroundings")
        .of(0)
}

/// Of the amplifier placed twice, the second turned and mirrored, a wire of
/// the top's across the second alone reopens its metal rules alone: the
/// second's box is its turned cell's, and the first sees nothing.
#[test]
fn a_wire_across_one_turned_sibling_is_that_siblings_alone() {
    let tree = amplifier_and(
        vec![shape("m2", "clk", 104_000, -20_000, 104_500, 30_000)],
        vec![placement("X2", "amp", 100_000, 0, 90, true)],
        vec![],
    );
    let modules = no_modules();
    let surroundings = Surroundings::new(&tree, &modules, &rules()).expect("surroundings");
    let bounds = surroundings.bounds();
    assert_eq!(
        bounds.placed(0),
        Some(Rect::new(-1_000, -1_000, 5_000, 9_000))
    );
    assert_eq!(
        bounds.placed(1),
        Some(Rect::new(99_000, -1_000, 109_000, 5_000))
    );
    assert_eq!(surroundings.of(0), Interference::default());
    assert_eq!(
        surroundings.of(1),
        Interference {
            metal_layers: vec!["m2"],
            under: true,
            ..Interference::default()
        }
    );
}

/// A wire along the box's edge shares no area with it and reopens nothing;
/// a nm over the edge, it reopens its layer's metal rules.
#[test]
fn a_conductor_must_share_area_with_the_box() {
    let along = amplifier_and(
        vec![shape("m3", "x", 5_000, 0, 6_000, 1_000)],
        vec![],
        vec![],
    );
    assert_eq!(interference_of_x1(&along), Interference::default());
    let over = amplifier_and(
        vec![shape("m3", "x", 4_999, 0, 6_000, 1_000)],
        vec![],
        vec![],
    );
    assert_eq!(
        interference_of_x1(&over),
        Interference {
            metal_layers: vec!["m3"],
            under: true,
            ..Interference::default()
        }
    );
}

/// A sibling that holds a dummy transistor alone, a layout's own, meets
/// the box at its edge, turned, or at a corner, and reopens the rules that
/// devices near it change, and the active ones; a nm away it doesn't.
#[test]
fn a_sibling_of_a_dummy_alone_meets_the_box() {
    let dummy = || {
        let record = Device {
            name: "MD".to_string(),
            kind: Some(device::Kind::Mosfet(Box::default())),
            ..Default::default()
        };
        cell_of(
            "dummy",
            vec![
                shape(DIFFUSION, "", 0, 0, 200, 1_000),
                shape(POLY, "", 50, -200, 150, 1_200),
            ],
            vec![],
            Geometry {
                dummies: vec![record],
                ..Default::default()
            },
        )
    };
    let near = Interference {
        device_overlap: true,
        active: true,
        ..Interference::default()
    };
    // Its diffusion at the edge; turned by 270 degrees, its box
    // (-200, -200)-(1200, 0), its poly at the edge; its poly's corner at the
    // box's, (5000, 9000), its diffusion above the box; a nm away.
    for (x, y, rotation, expected) in [
        (5_000, 0, 0, near.clone()),
        (5_200, 0, 270, near.clone()),
        (4_950, 9_200, 0, near.clone()),
        (5_001, 0, 0, Interference::default()),
    ] {
        let tree = amplifier_and(
            vec![],
            vec![placement("XD", "dummy", x, y, rotation, false)],
            vec![dummy()],
        );
        assert_eq!(
            interference_of_x1(&tree),
            expected,
            "at ({x}, {y}) by {rotation}"
        );
    }
}

/// An n-well of the top's, or of a turned cell inside a sibling, within
/// `WELL_REACH_NM` of the box, its edge on the reach's included, reopens the
/// well rules; a nm further, nothing.
#[test]
fn a_well_reaches_the_box_within_its_reach_edge_included() {
    let reach = Interference {
        nwell_halo: true,
        ..Interference::default()
    };
    let right = 5_000 + WELL_REACH_NM;
    let below = -1_000 - WELL_REACH_NM;
    for (rect, expected) in [
        ((right, 0, right + 1_000, 1_000), reach.clone()),
        ((0, below - 1_000, 1_000, below), reach.clone()),
        (
            (right + 1, 0, right + 1_001, 1_000),
            Interference::default(),
        ),
    ] {
        let (x0, y0, x1, y1) = rect;
        let tree = amplifier_and(vec![shape(NWELL, "", x0, y0, x1, y1)], vec![], vec![]);
        assert_eq!(interference_of_x1(&tree), expected, "{rect:?}");
    }
    // The well cell's n-well, (0, 0)-(1000, 1000), turned by 180 degrees in
    // its holder, (-1000, -1000)-(0, 0), the holder placed so that it
    // starts at the reach and a nm past it.
    for (x, expected) in [
        (right + 1_000, reach.clone()),
        (right + 1_001, Interference::default()),
    ] {
        let well = cell_of(
            "well",
            vec![shape(NWELL, "", 0, 0, 1_000, 1_000)],
            vec![],
            Geometry::default(),
        );
        let holder = cell_of(
            "holder",
            vec![],
            vec![placement("W", "well", 0, 0, 180, false)],
            Geometry::default(),
        );
        let tree = amplifier_and(
            vec![],
            vec![placement("XH", "holder", x, 500, 0, false)],
            vec![well, holder],
        );
        assert_eq!(interference_of_x1(&tree), expected, "holder at {x}");
    }
}

/// A resistor's body and a capacitor's top plate are devices, the plate a
/// metal too; a cut to diffusion is active and no device, a via above
/// neither, and none of them is under the metal of `UNDER_METALS`.
#[test]
fn each_kind_of_layer_reopens_its_own_rules() {
    let edge = |layer: &str| {
        amplifier_and(
            vec![shape(layer, "", 5_000, 0, 6_000, 1_000)],
            vec![],
            vec![],
        )
    };
    assert_eq!(
        interference_of_x1(&edge(RESISTOR)),
        Interference {
            device_overlap: true,
            ..Interference::default()
        }
    );
    assert_eq!(
        interference_of_x1(&edge(CONTACT)),
        Interference {
            active: true,
            ..Interference::default()
        }
    );
    assert_eq!(interference_of_x1(&edge(VIA)), Interference::default());
    let plate = amplifier_and(
        vec![shape("capm", "", 4_000, 0, 6_000, 1_000)],
        vec![],
        vec![],
    );
    assert_eq!(
        interference_of_x1(&plate),
        Interference {
            metal_layers: vec!["capm"],
            under: true,
            device_overlap: true,
            ..Interference::default()
        }
    );
    let tap = amplifier_and(
        vec![shape("tap", "b", 4_000, 0, 6_000, 1_000)],
        vec![],
        vec![],
    );
    assert_eq!(
        interference_of_x1(&tap),
        Interference {
            under: true,
            ..Interference::default()
        }
    );
}

/// The top's netlist joins two ports of an instance to one net: not where
/// they are on two nets or on none, nor for an instance that the netlist
/// hasn't, nor for a top of no netlist; an instance that draws nothing has
/// no box and is joined all the same.
#[test]
fn ports_joined_by_the_tops_netlist_are_aliased() {
    let connected = |name: &str, a: &str, b: &str| Instance {
        name: name.to_string(),
        module: "amp".to_string(),
        connections: vec![
            Connection {
                port: "a".to_string(),
                net: a.to_string(),
                ..Default::default()
            },
            Connection {
                port: "b".to_string(),
                net: b.to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut last = connected("X2", "n1", "n1");
    last.connections.push(Connection {
        port: "b".into(),
        net: "n2".into(),
        ..Default::default()
    });
    let netlist = Netlist {
        instances: vec![
            connected("X1", "n1", "n2"),
            connected("X1", "n1", "n1"),
            last,
            connected("X3", "", ""),
            connected("X5", "n3", "n3"),
        ],
        ..Default::default()
    };
    let package = Package {
        modules: vec![Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(netlist))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let modules: HashMap<&str, &Module> = (package.modules.iter())
        .map(|m| (m.name.as_str(), m))
        .collect();
    let tree = amplifier_and(
        vec![],
        vec![
            placement("X2", "amp", 100_000, 0, 0, false),
            placement("X3", "amp", 200_000, 0, 0, false),
            placement("X4", "amp", 300_000, 0, 0, false),
            placement("X5", "empty", 400_000, 0, 0, false),
        ],
        vec![cell_of("empty", vec![], vec![], Geometry::default())],
    );
    let surroundings = Surroundings::new(&tree, &modules, &rules()).expect("surroundings");
    let aliased: Vec<bool> = (0..5).map(|at| surroundings.of(at).aliased).collect();
    assert_eq!(aliased, [true, false, false, false, true]);
    assert_eq!(surroundings.bounds().placed(4), None);
    assert_eq!(
        surroundings.of(4),
        Interference {
            aliased: true,
            ..Interference::default()
        }
    );
    let unwired = Surroundings::new(&tree, &no_modules(), &rules()).expect("surroundings");
    assert!((0..5).all(|at| !unwired.of(at).aliased));
}

/// A conductor or an active shape reopens its rules whatever the ports; a
/// join reopens the no unrelated conductors only where the instance found
/// some, and the active rules only where it asks for the same contact
/// positions.
#[test]
fn a_join_reopens_rules_only_where_it_may_change_them() {
    for (under, active, aliased) in [
        (false, false, false),
        (true, true, false),
        (false, false, true),
        (true, true, true),
    ] {
        let found = Interference {
            under,
            active,
            aliased,
            ..Interference::default()
        };
        for asked in [false, true] {
            assert_eq!(found.under_or_alias(asked), under || (aliased && asked));
            assert_eq!(found.active_fallback(asked), active || (aliased && asked));
        }
    }
}

/// Around the amplifier placed inside a holder of the top's instance `XH`,
/// the conductors are the top's and the holder's own, as `Tree::flat`
/// names them, and not the amplifier's; the wells, every n-well but the
/// amplifier's; the devices, the holder's own transistor.
#[test]
fn a_placements_surroundings_are_all_but_its_own_shapes() {
    let holder = cell_of(
        "holder",
        vec![
            shape("m1", "h", 0, 0, 5_000, 500),
            shape(DIFFUSION, "", -3_000, 0, -2_000, 1_000),
            shape(NWELL, "", -4_000, -1_000, -1_000, 2_000),
        ],
        vec![placement("D", "amp", 0, 0, 90, false)],
        Geometry::default(),
    );
    let tree = amplifier_and(
        vec![shape("m2", "clk", -20_000, 0, 20_000, 500)],
        vec![placement("XH", "holder", 50_000, 0, 0, false)],
        vec![holder],
    );
    let modules = no_modules();
    let surroundings = Surroundings::new(&tree, &modules, &rules()).expect("surroundings");
    let bounds = surroundings.bounds();
    let inside = bounds.place_of(&["XH", "D"]).expect("a place");
    assert_eq!(inside, [1, 0]);
    let region = Rect::new(-20_000, -20_000, 80_000, 20_000);
    let found: Vec<(String, String)> = (surroundings.conductors(region, &inside).iter())
        .map(|flat| (flat.path.to_string(), flat.message(&tree).layer.clone()))
        .collect();
    let named = |path: &str, layer: &str| (path.to_string(), layer.to_string());
    assert_eq!(
        found,
        [
            named("", "m2"),
            named("X1", DIFFUSION),
            named("X1", DIFFUSION),
            named("X1", DIFFUSION),
            named("X1", POLY),
            named("X1", "m1"),
            named("XH", "m1"),
            named("XH", DIFFUSION),
        ]
    );
    let wells: Vec<String> = (surroundings.wells(&inside).iter())
        .map(|flat| flat.path.to_string())
        .collect();
    assert_eq!(wells, ["X1", "XH"]);
    let devices: Vec<(Vec<usize>, String)> = (surroundings
        .devices(Rect::new(45_000, -5_000, 49_000, 5_000), &inside)
        .into_iter())
    .map(|cell| (cell.place, cell.path.to_string()))
    .collect();
    assert_eq!(devices, [(vec![1], "XH".to_string())]);
    assert_eq!(
        bounds.transform(&inside),
        Some(geometry::Transform {
            x: 50_000,
            y: 0,
            rotation: 90,
            mirror: false
        })
    );
}

#[test]
fn repeated_placements_read_the_netlist_once() {
    let tree = amplifier_and(
        vec![],
        (2..=1024)
            .map(|i| placement(&format!("X{i}"), "amp", i * 100_000, 0, 0, false))
            .collect(),
        vec![],
    );
    let instances: Vec<_> = (1..=1024)
        .rev()
        .map(|i| Instance {
            name: format!("X{i}"),
            module: "amp".into(),
            connections: ["a", "b"]
                .into_iter()
                .map(|port| Connection {
                    port: port.into(),
                    net: if i % 2 == 0 { "shared" } else { port }.into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
        .collect();
    let mut reads = 0;
    let aliases = port_aliases(&tree, instances.iter().inspect(|_| reads += 1));
    assert_eq!(reads, instances.len());
    assert_eq!(aliases, (1..=1024).map(|i| i % 2 == 0).collect::<Vec<_>>());
}
