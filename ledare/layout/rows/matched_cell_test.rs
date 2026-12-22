// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The records of the blocks that rows of cells place (`rows/matched.rs`,
//! `placed.proto`'s `Rows.matched_groups` and `Rows.placed_channels`), on
//! `testdata/matched.txtpb`'s cells and `matched_circuit.txtpb`'s `host`,
//! held to what the matching test reads of the finished cell: each member's
//! gates where `fingers::recognised` finds them in the parent's flat cell,
//! and its nets as `cell_tree::Nets` names them.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, Placement, Rect as RectMessage, Shape as ShapeMessage, cell,
};
use cell_tree::{Nets, Tree};
use circuit_rust_proto::ledare::{Module, Mosfet, Package, device, module};
use geometry::{Rect, Transform};
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows as message;
use rows::declarations::Instances;
use rows::messages::{gap_message, place, row_message};
use rows::native::{Native, StatedGap};
use rows::text::Value;

const PDK: &str = "gf180mcuD";

fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the file's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).expect("the file's bytes")
}

fn matched_library(top: &str, names: &[&str]) -> Library {
    let mut found = Library::decode_from_slice(&runfile("MATCHED")).expect("matched cells decode");
    found.pdk = PDK.to_string();
    found.top = top.to_string();
    found.cells.retain(|c| names.contains(&c.name.as_str()));
    found
}

fn cells_row(name: &str, cells: &[&str], mirrored: &[&str], turned: &[(&str, i64)]) -> Native {
    Native::Instances(Instances {
        left: cells.iter().map(|c| c.to_string()).collect(),
        right: None,
        name: Value::from(name),
        mirrored: mirrored.iter().map(|c| c.to_string()).collect(),
        turned: turned.iter().map(|(c, d)| (c.to_string(), *d)).collect(),
        source: Some("host.stk:3".into()),
    })
}

fn rect_of(r: &RectMessage) -> Rect {
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

fn rect_message(r: Rect) -> RectMessage {
    RectMessage {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

fn bottom_left(mut rects: Vec<Rect>) -> Vec<Rect> {
    rects.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
    rects
}

fn mosfets_of(module: &Module) -> Vec<(String, Mosfet)> {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return Vec::new();
    };
    netlist
        .devices
        .iter()
        .filter_map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => Some((d.name.clone(), (**m).clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn each_members_gates_and_nets_are_the_matching_tests() {
    // host's XP, mirrored and turned a quarter, its inputs and drains each on
    // one net; XA's XP, one level down, mirrored and turned there; and XS,
    // which sub's subcell core draws beside sub's MH, sub turned a half: the
    // cell assembled as `finish` assembles it, the subcell flattened, its
    // shapes and its blocks the layout's.
    let pdk = Pdk::decode_from_slice(&runfile("GF180MCUD")).expect("descriptor decodes");
    let package = Package::decode_from_slice(&runfile("MATCHED_CIRCUIT")).expect("circuit decodes");
    let modules_by_name: BTreeMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();

    let strings = |items: &[&str]| items.iter().map(|i| i.to_string()).collect();
    let sub_library = matched_library("host/sub", &["host/sub", "pair"]);
    let sub = message::Subcell {
        part: MessageField::some(Part {
            name: "sub".into(),
            devices: strings(&["MH"]),
            instances: strings(&["XS"]),
            ports: strings(&["hd", "hg", "sp", "sx", "vss"]),
            subcells: strings(&["core"]),
            ..Default::default()
        }),
        cells: MessageField::some(sub_library.clone()),
        ..Default::default()
    };

    let declared_rows = [
        cells_row("r1", &["XP"], &["XP"], &[("XP", 90)]),
        cells_row("r2", &["XA"], &[], &[]),
        cells_row("r3", &["sub"], &[], &[("sub", 180)]),
    ];
    let pair_lib = matched_library("pair", &["pair"]);
    let parallel_lib = matched_library("parallel", &["parallel"]);
    let wrap_lib = matched_library("wrap", &["wrap", "pair"]);

    let request = message::PlaceRequest {
        rules: MessageField::some(pdk.clone()),
        declarations: MessageField::some(message::Declarations {
            frames: vec![message::DeclaredFrame {
                name: String::new(),
                rows: declared_rows.iter().map(row_message).collect(),
                gaps: (1..declared_rows.len())
                    .map(|_| gap_message(&StatedGap::AtLeast(0)))
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        circuit: MessageField::some(modules_by_name["host"].clone()),
        cells: vec![pair_lib.clone(), parallel_lib, wrap_lib.clone()],
        modules: package
            .modules
            .iter()
            .filter(|m| m.name != "host")
            .cloned()
            .collect(),
        subcells: vec![sub],
        ..Default::default()
    };

    let placed = match place(&request).result {
        Some(message::place_result::Result::Placed(placed)) => *placed,
        other => panic!("host's rows did not place: {other:?}"),
    };
    let rows = placed.rows.as_option().expect("placed rows");

    // Assemble `host`'s finished cell as `finish` assembles it: flatten `sub`'s
    // shapes and compose its inner placements, and place every other block as
    // a cell instance.
    let sub_geom = sub_library
        .cells
        .iter()
        .find(|c| c.name == "host/sub")
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g.as_ref()),
            _ => None,
        })
        .expect("host/sub geometry");

    let mut host_geometry = Geometry::default();
    let mut cell_defs: BTreeMap<String, Cell> = BTreeMap::new();
    for lib in [&pair_lib, &wrap_lib, &sub_library] {
        for c in &lib.cells {
            if c.name != "host/sub" {
                cell_defs.entry(c.name.clone()).or_insert_with(|| c.clone());
            }
        }
    }

    for placed_row in &placed.placed_rows {
        for p in &placed_row.placements {
            let transform = Transform {
                x: p.x,
                y: p.y,
                rotation: p.rotation,
                mirror: p.mirror,
            };
            if p.name == "sub" {
                for shape in &sub_geom.shapes {
                    let moved = transform.rect(&cell_tree::rect(shape.rect.as_option()));
                    host_geometry.shapes.push(ShapeMessage {
                        layer: shape.layer.clone(),
                        net: shape.net.clone(),
                        rect: MessageField::some(rect_message(moved)),
                        ..Default::default()
                    });
                }
                for inner in &sub_geom.placements {
                    let inner_t = Transform {
                        x: inner.x,
                        y: inner.y,
                        rotation: inner.rotation,
                        mirror: inner.mirror,
                    };
                    let composed = inner_t.then(&transform);
                    host_geometry.placements.push(Placement {
                        name: inner.name.clone(),
                        cell: inner.cell.clone(),
                        x: composed.x,
                        y: composed.y,
                        rotation: composed.rotation,
                        mirror: composed.mirror,
                        ..Default::default()
                    });
                }
            } else {
                host_geometry.placements.push(Placement {
                    name: p.name.clone(),
                    cell: p.cell.clone(),
                    x: p.x,
                    y: p.y,
                    rotation: p.rotation,
                    mirror: p.mirror,
                    ..Default::default()
                });
            }
        }
    }

    let mut library_cells = vec![Cell {
        name: "host".into(),
        body: Some(cell::Body::Geometry(Box::new(host_geometry))),
        ..Default::default()
    }];
    library_cells.extend(cell_defs.into_values());
    let library = Library {
        top: "host".into(),
        pdk: PDK.into(),
        cells: library_cells,
        ..Default::default()
    };

    let tree = Tree::read(library.encode_to_vec()).expect("assembled library decodes");
    let flat_items: Vec<cell_tree::Flat> = tree
        .flat(0)
        .map(|item| item.expect("flat shape does not overflow"))
        .collect();
    let flat: Vec<fingers::Flat<'_>> = flat_items
        .iter()
        .map(|item| {
            let shape = item.message(&tree);
            fingers::Flat {
                path: &item.path,
                layer: &shape.layer,
                rect: item.rect,
                net: &shape.net,
                scope: &shape.scope,
            }
        })
        .collect();
    let walk_items: Vec<(Rc<str>, usize)> = tree.walk(0, "").collect();
    let walk: Vec<fingers::Placed<'_>> = walk_items
        .iter()
        .map(|(path, cell_at)| {
            let dummies = tree
                .geometry(*cell_at)
                .dummies
                .iter()
                .filter_map(|d| match &d.kind {
                    Some(device::Kind::Mosfet(m)) => Some((d.name.clone(), (**m).clone())),
                    _ => None,
                })
                .collect();
            fingers::Placed {
                path,
                name: tree.name(*cell_at),
                external: tree.external(*cell_at).is_some(),
                dummies,
                fingers: Vec::new(),
            }
        })
        .collect();
    let module_mosfets: Vec<(&str, Vec<(String, Mosfet)>)> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), mosfets_of(m)))
        .collect();
    let classes = fingers::Classes::of(&pdk.layout);
    let recognised = fingers::recognised(&flat, &walk, &module_mosfets, &classes)
        .expect("finished cell fingers");
    let nets = Nets::new(&tree, 0, &package);
    let cell_names: BTreeMap<&str, &str> = walk_items
        .iter()
        .map(|(path, cell_at)| (path.as_ref(), tree.name(*cell_at)))
        .collect();

    let group_names: Vec<&str> = rows
        .matched_groups
        .iter()
        .map(|g| g.group.as_str())
        .collect();
    assert_eq!(group_names, ["XA/XP/M1+M2", "XP/M1+M2", "XS/M1+M2"]);
    for group in &rows.matched_groups {
        assert_eq!(group.held.len(), 2, "{group:?}");
        for member in &group.held {
            let (path, device) = member
                .member
                .rsplit_once('/')
                .unwrap_or(("", member.member.as_str()));
            let expected_channels = bottom_left(
                recognised
                    .iter()
                    .filter(|f| f.path == path && f.device == device)
                    .map(|f| f.channel)
                    .collect(),
            );
            let actual_channels: Vec<Rect> = member.channels.iter().map(rect_of).collect();
            assert_eq!(actual_channels, expected_channels, "{}", member.member);

            let cell_name = cell_names[path];
            let mosfet = mosfets_of(modules_by_name[cell_name])
                .into_iter()
                .find(|(name, _)| name == device)
                .map(|(_, m)| m)
                .unwrap_or_else(|| panic!("no MOSFET {device} in {cell_name}"));
            let expected_nets: Vec<String> = [mosfet.d, mosfet.g, mosfet.s, mosfet.b]
                .iter()
                .map(|n| nets.net(path, n))
                .collect::<BTreeSet<String>>()
                .into_iter()
                .collect();
            assert_eq!(member.nets, expected_nets, "{}", member.member);
        }
    }

    // Each cell's channels: every diffusion shape of no net of the blocks that
    // it holds, its dummy's among them; none of MH, the layout's.
    let owners: Vec<(&str, &str)> = rows
        .placed_channels
        .iter()
        .map(|c| (c.instance.as_str(), c.row.as_str()))
        .collect();
    assert_eq!(owners, [("XA", "r2"), ("XP", "r1"), ("XS", "r3")]);
    for c in &rows.placed_channels {
        let prefix = format!("{}/", c.instance);
        let expected = bottom_left(
            flat.iter()
                .filter(|s| {
                    s.layer == "diff"
                        && s.net.is_empty()
                        && (s.path == c.instance || s.path.starts_with(&prefix))
                })
                .map(|s| s.rect)
                .collect(),
        );
        let actual: Vec<Rect> = c.channels.iter().map(rect_of).collect();
        assert_eq!(actual, expected, "{}", c.instance);
        assert_eq!(actual.len(), 5, "{}", c.instance);
    }
}
