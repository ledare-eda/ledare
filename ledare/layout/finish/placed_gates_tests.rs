// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! placed_gates.py's `placed_groups` on its tests' cases and a few more,
//! each answer what the Python gave on the same hierarchy before its port:
//! the pair of matched_pair_case.py, as its rows place it, placed by a
//! parent mirrored and moved and inside another block turned, turned a
//! quarter, beside a fill, drawn elsewhere, of a group that asks for
//! neither property, recorded by the rows, as a subcell's cell, and with a
//! dummy of a member's name. Each module is the Python's own message's
//! bytes. placed_gates_test.py tests the check through `Layout.finish`.

use std::convert::Infallible;

use buffa::Message;
use circuit_rust_proto::ledare::Device;

use super::*;

/// A cell of a case: its flags, own shapes, dummies (each a `Device`'s
/// bytes, in hex) and instances, each its name, transform (x, y, rotation,
/// mirror) and cell, by its index.
#[allow(clippy::type_complexity)]
struct CellCase {
    subcell: bool,
    external: bool,
    shapes: &'static [(&'static str, i64, i64, i64, i64, &'static str)],
    dummies: &'static [&'static str],
    instances: &'static [(&'static str, (i64, i64, i64, bool), usize)],
}

/// A block of a case: its module, its message's bytes in hex, and the
/// blocks that it places, by instance name, each by its index.
struct BlockCase {
    module: &'static str,
    blocks: &'static [(&'static str, usize)],
}

/// A group that a case's `placed_groups` gives: a record, by its index, or
/// one recognised, with each MOSFET member's path, nets, instance, row and
/// channels.
#[allow(clippy::type_complexity)]
enum Expected {
    Recorded(usize),
    Found {
        group: &'static str,
        members: &'static [&'static str],
        unrelated: bool,
        equal: bool,
        held: &'static [(
            &'static str,
            &'static [&'static str],
            &'static str,
            &'static str,
            &'static [Rect],
        )],
    },
}

#[allow(clippy::type_complexity)]
struct Case {
    name: &'static str,
    cells: &'static [CellCase],
    blocks: &'static [BlockCase],
    cell: usize,
    block: usize,
    by_rows: &'static [&'static str],
    recorded: &'static [(&'static str, &'static [(&'static str, usize)])],
    groups: &'static [Expected],
    fingers: &'static [(&'static str, i64)],
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|k| u8::from_str_radix(&text[k..k + 2], 16).expect("hex"))
        .collect()
}

/// A case's hierarchy, as plain data, and the reads that the walk made.
struct Fixture {
    case: &'static Case,
    modules: Vec<Rc<Module>>,
    asked: Vec<String>,
}

impl Fixture {
    fn new(case: &'static Case) -> Fixture {
        let modules = case
            .blocks
            .iter()
            .map(|b| Rc::new(Module::decode_from_slice(&unhex(b.module)).expect("a module")))
            .collect();
        Fixture {
            case,
            modules,
            asked: Vec::new(),
        }
    }
}

impl Hierarchy for Fixture {
    type Cell = usize;
    type Block = usize;
    type Error = Infallible;

    fn instances(&mut self, cell: &usize) -> Result<Vec<Placement<usize>>, Infallible> {
        self.asked.push(format!("instances {cell}"));
        Ok(self.case.cells[*cell]
            .instances
            .iter()
            .map(|&(name, (x, y, rotation, mirror), cell)| Placement {
                name: name.to_owned(),
                transform: Transform::checked(x, y, rotation, mirror).expect("a transform"),
                cell,
            })
            .collect())
    }

    fn subcell(&mut self, cell: &usize) -> Result<bool, Infallible> {
        Ok(self.case.cells[*cell].subcell)
    }

    fn external(&mut self, cell: &usize) -> Result<bool, Infallible> {
        Ok(self.case.cells[*cell].external)
    }

    fn shapes(&mut self, cell: &usize) -> Result<Vec<Drawn>, Infallible> {
        self.asked.push(format!("shapes {cell}"));
        Ok(self.case.cells[*cell]
            .shapes
            .iter()
            .map(|&(layer, x0, y0, x1, y1, net)| Drawn {
                layer: layer.to_owned(),
                rect: Rect::new(x0, y0, x1, y1),
                net: net.to_owned(),
            })
            .collect())
    }

    fn dummies(&mut self, cell: &usize) -> Result<Vec<(String, Mosfet)>, Infallible> {
        Ok(self.case.cells[*cell]
            .dummies
            .iter()
            .map(|bytes| {
                let d = Device::decode_from_slice(&unhex(bytes)).expect("a device");
                let mosfet = match d.kind {
                    Some(device::Kind::Mosfet(m)) => *m,
                    _ => Mosfet::default(),
                };
                (d.name, mosfet)
            })
            .collect())
    }

    fn fingers(&mut self, _: &usize) -> Result<Vec<(Rect, String)>, Infallible> {
        Ok(Vec::new())
    }

    fn module(&mut self, block: &usize) -> Result<Rc<Module>, Infallible> {
        Ok(self.modules[*block].clone())
    }

    fn places(&mut self, block: &usize, name: &str) -> Result<bool, Infallible> {
        self.asked.push(format!("places {block} {name}"));
        Ok(self.case.blocks[*block]
            .blocks
            .iter()
            .any(|(n, _)| *n == name))
    }

    fn instance(&mut self, block: &usize, name: &str) -> Result<usize, Infallible> {
        Ok(self.case.blocks[*block]
            .blocks
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, b)| *b)
            .expect("an instance that the block places"))
    }

    fn by_rows(&mut self, name: &str) -> Result<bool, Infallible> {
        self.asked.push(format!("by_rows {name}"));
        Ok(self.case.by_rows.contains(&name))
    }

    fn identity(&mut self, cell: &usize, block: &usize) -> (usize, usize) {
        (*cell, *block)
    }
}

fn expected(case: &Case) -> PlacedGroups {
    PlacedGroups {
        groups: case
            .groups
            .iter()
            .map(|g| match g {
                Expected::Recorded(k) => Group::Recorded(*k),
                Expected::Found {
                    group,
                    members,
                    unrelated,
                    equal,
                    held,
                } => Group::Found(MatchedGroup {
                    group: (*group).to_owned(),
                    members: members.iter().map(|m| (*m).to_owned()).collect(),
                    no_unrelated_conductors: *unrelated,
                    equal_metal_coverage: *equal,
                    held: held
                        .iter()
                        .map(|&(member, nets, instance, row, channels)| MatchedMember {
                            member: member.to_owned(),
                            nets: nets.iter().map(|n| (*n).to_owned()).collect(),
                            instance: instance.to_owned(),
                            row: row.to_owned(),
                            channels: channels.to_vec(),
                        })
                        .collect(),
                }),
            })
            .collect(),
        fingers: case
            .fingers
            .iter()
            .map(|&(m, n)| (m.to_owned(), n))
            .collect(),
    }
}

fn recorded(case: &Case) -> Vec<Recorded> {
    case.recorded
        .iter()
        .map(|&(group, held)| Recorded {
            group: group.to_owned(),
            held: held.iter().map(|&(m, n)| (m.to_owned(), n)).collect(),
        })
        .collect()
}

#[test]
fn the_groups_are_the_pythons_on_each_case() {
    for case in CASES {
        let mut fixture = Fixture::new(case);
        let found = placed_groups(&mut fixture, &case.cell, &case.block, &recorded(case))
            .unwrap_or_else(|refusal| panic!("{}: {refusal:?}", case.name));
        assert_eq!(found, expected(case), "{}", case.name);
    }
}

#[test]
fn a_row_of_cells_cell_is_asked_of_by_rows_at_the_top_alone_and_read_for_nothing() {
    // The record's case: XC, which a row of cells places, is asked of
    // `by_rows` and passed, its cell not read for it; X1, at the top, is
    // asked too, and X3 inside it isn't. X3 places the pair's cell that XC
    // does, which is read once, for X3.
    let case = CASES
        .iter()
        .find(|c| c.name == "recorded")
        .expect("the case");
    let mut fixture = Fixture::new(case);
    placed_groups(&mut fixture, &case.cell, &case.block, &recorded(case)).expect("groups");
    let rows: Vec<&str> = fixture
        .asked
        .iter()
        .filter(|a| a.starts_with("by_rows"))
        .map(String::as_str)
        .collect();
    assert_eq!(rows, ["by_rows XC", "by_rows X1"]);
    let xc = case.cells[case.cell].instances[0].2;
    let read = fixture
        .asked
        .iter()
        .filter(|a| **a == format!("shapes {xc}"))
        .count();
    assert_eq!(read, 1);
}

#[test]
fn names_order_naturally_as_the_pythons_key_did() {
    let names: Vec<String> = NAMES.iter().map(|n| (*n).to_owned()).collect();
    let order = sorted_naturally::<Infallible>(&names).expect("names of ASCII digits");
    assert_eq!(order, ORDER);
}

#[test]
fn a_name_of_another_numeric_character_is_refused() {
    for name in ["M\u{0662}", "M\u{00b2}", "\u{2168}"] {
        assert!(
            matches!(natural::<Infallible>(name), Err(Refusal::Digit(n)) if n == name),
            "{name}"
        );
    }
}

/// A chain of cells, each placing the next as its instance X, of blocks
/// each placing the next likewise, `depth` deep, as commit d8fdd8789 drew one
/// 8,000 deep, which recursion through Python stopped at its limit and
/// through Rust crashed: the cells entered, counted.
struct Chain {
    depth: usize,
    modules: Vec<Rc<Module>>,
    entered: usize,
}

impl Chain {
    fn new(depth: usize) -> Chain {
        let modules = (0..=depth)
            .map(|k| {
                let instances = if k < depth {
                    vec![circuit_rust_proto::ledare::Instance {
                        name: "X".to_owned(),
                        module: format!("m{}", k + 1),
                        ..Default::default()
                    }]
                } else {
                    Vec::new()
                };
                Rc::new(Module {
                    name: format!("m{k}"),
                    body: Some(module::Body::Netlist(Box::new(
                        circuit_rust_proto::ledare::Netlist {
                            instances,
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                })
            })
            .collect();
        Chain {
            depth,
            modules,
            entered: 0,
        }
    }
}

impl Hierarchy for Chain {
    type Cell = usize;
    type Block = usize;
    type Error = Infallible;

    fn instances(&mut self, cell: &usize) -> Result<Vec<Placement<usize>>, Infallible> {
        self.entered += 1;
        if *cell == self.depth {
            return Ok(Vec::new());
        }
        Ok(vec![Placement {
            name: "X".to_owned(),
            transform: Transform::checked(0, 1, 0, false).expect("a transform"),
            cell: cell + 1,
        }])
    }

    fn subcell(&mut self, _: &usize) -> Result<bool, Infallible> {
        Ok(false)
    }

    fn external(&mut self, _: &usize) -> Result<bool, Infallible> {
        Ok(false)
    }

    fn shapes(&mut self, _: &usize) -> Result<Vec<Drawn>, Infallible> {
        Ok(Vec::new())
    }

    fn dummies(&mut self, _: &usize) -> Result<Vec<(String, Mosfet)>, Infallible> {
        Ok(Vec::new())
    }

    fn fingers(&mut self, _: &usize) -> Result<Vec<(Rect, String)>, Infallible> {
        Ok(Vec::new())
    }

    fn module(&mut self, block: &usize) -> Result<Rc<Module>, Infallible> {
        Ok(self.modules[*block].clone())
    }

    fn places(&mut self, block: &usize, name: &str) -> Result<bool, Infallible> {
        Ok(*block < self.depth && name == "X")
    }

    fn instance(&mut self, block: &usize, _: &str) -> Result<usize, Infallible> {
        Ok(block + 1)
    }

    fn by_rows(&mut self, _: &str) -> Result<bool, Infallible> {
        Ok(false)
    }

    fn identity(&mut self, cell: &usize, block: &usize) -> (usize, usize) {
        (*cell, *block)
    }
}

#[test]
fn a_chain_8000_blocks_deep_is_walked_whole() {
    let mut chain = Chain::new(8000);
    let found = placed_groups(&mut chain, &0, &0, &[]).expect("groups");
    assert_eq!(
        found,
        PlacedGroups {
            groups: Vec::new(),
            fingers: Vec::new()
        }
    );
    assert_eq!(chain.entered, 8001);
}

/// Two cells that place each other, of two blocks that place each other,
/// a hierarchy that places itself.
struct Cycle(Chain);

impl Hierarchy for Cycle {
    type Cell = usize;
    type Block = usize;
    type Error = Infallible;

    fn instances(&mut self, cell: &usize) -> Result<Vec<Placement<usize>>, Infallible> {
        self.0.entered += 1;
        Ok(vec![Placement {
            name: "X".to_owned(),
            transform: Transform::checked(0, 1, 0, false).expect("a transform"),
            cell: (cell + 1) % 2,
        }])
    }

    fn subcell(&mut self, _: &usize) -> Result<bool, Infallible> {
        Ok(false)
    }

    fn external(&mut self, _: &usize) -> Result<bool, Infallible> {
        Ok(false)
    }

    fn shapes(&mut self, _: &usize) -> Result<Vec<Drawn>, Infallible> {
        Ok(Vec::new())
    }

    fn dummies(&mut self, _: &usize) -> Result<Vec<(String, Mosfet)>, Infallible> {
        Ok(Vec::new())
    }

    fn fingers(&mut self, _: &usize) -> Result<Vec<(Rect, String)>, Infallible> {
        Ok(Vec::new())
    }

    fn module(&mut self, block: &usize) -> Result<Rc<Module>, Infallible> {
        Ok(self.0.modules[*block].clone())
    }

    fn places(&mut self, _: &usize, name: &str) -> Result<bool, Infallible> {
        Ok(name == "X")
    }

    fn instance(&mut self, block: &usize, _: &str) -> Result<usize, Infallible> {
        Ok((block + 1) % 2)
    }

    fn by_rows(&mut self, _: &str) -> Result<bool, Infallible> {
        Ok(false)
    }

    fn identity(&mut self, cell: &usize, block: &usize) -> (usize, usize) {
        (*cell, *block)
    }
}

#[test]
fn a_hierarchy_that_places_itself_is_refused() {
    // The Python's recursion stopped at its limit, a RecursionError; the
    // walk refuses where a cell and its block meet again within themselves,
    // having entered the two and the first again.
    let mut cycle = Cycle(Chain::new(1));
    let found = placed_groups(&mut cycle, &0, &0, &[]);
    assert!(matches!(found, Err(Refusal::Cycle)), "{found:?}");
    assert_eq!(cycle.0.entered, 3);
}

#[test]
fn a_channel_moved_past_64_bits_is_refused_as_pythons_transform_refused_it() {
    // The parent's case, its XC moved to the 64 bits' end.
    let case = CASES
        .iter()
        .find(|c| c.name == "parent_sky130A")
        .expect("the case");
    let mut fixture = Fixture::new(case);
    struct Far<'f>(&'f mut Fixture);
    impl Hierarchy for Far<'_> {
        type Cell = usize;
        type Block = usize;
        type Error = Infallible;
        fn instances(&mut self, cell: &usize) -> Result<Vec<Placement<usize>>, Infallible> {
            let mut found = self.0.instances(cell)?;
            for p in &mut found {
                p.transform.x = i64::MAX - 100;
            }
            Ok(found)
        }
        fn subcell(&mut self, cell: &usize) -> Result<bool, Infallible> {
            self.0.subcell(cell)
        }
        fn external(&mut self, cell: &usize) -> Result<bool, Infallible> {
            self.0.external(cell)
        }
        fn shapes(&mut self, cell: &usize) -> Result<Vec<Drawn>, Infallible> {
            self.0.shapes(cell)
        }
        fn dummies(&mut self, cell: &usize) -> Result<Vec<(String, Mosfet)>, Infallible> {
            self.0.dummies(cell)
        }
        fn fingers(&mut self, _: &usize) -> Result<Vec<(Rect, String)>, Infallible> {
            Ok(Vec::new())
        }

        fn module(&mut self, block: &usize) -> Result<Rc<Module>, Infallible> {
            self.0.module(block)
        }
        fn places(&mut self, block: &usize, name: &str) -> Result<bool, Infallible> {
            self.0.places(block, name)
        }
        fn instance(&mut self, block: &usize, name: &str) -> Result<usize, Infallible> {
            self.0.instance(block, name)
        }
        fn by_rows(&mut self, name: &str) -> Result<bool, Infallible> {
            self.0.by_rows(name)
        }
        fn identity(&mut self, cell: &usize, block: &usize) -> (usize, usize) {
            self.0.identity(cell, block)
        }
    }
    let found = placed_groups(&mut Far(&mut fixture), &case.cell, &case.block, &[]);
    assert!(matches!(found, Err(Refusal::Past64Bits)), "{found:?}");
}

const NAMES: &[&str] = &[
    "M10", "M9", "M1", "Ma2", "Ma10", "M01", "M1a", "a", "_1", "M", "Mb", "M2_3", "M2_10",
];

/// `NAMES` as the Python's `sorted(..., key=_natural)` ordered them.
const ORDER: &[&str] = &[
    "M", "M1", "M01", "M1a", "M2_3", "M2_10", "M9", "M10", "Ma2", "Ma10", "Mb", "_1", "a",
];

const CASES: &[Case] = &[
    Case {
        name: "parent_gf180mcuD",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[
                    ("XC", (5000, -3000, 0, true), 1),
                    ("X1", (0, 40000, 0, false), 2),
                ],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[
                    ("contact", -870, 185, -650, 405, "vss"),
                    ("contact", -870, 655, -650, 875, "vss"),
                    ("contact", -870, 1125, -650, 1345, "vss"),
                    ("contact", -870, 1595, -650, 1815, "vss"),
                    ("m1", -890, 125, -630, 1875, "vss"),
                    ("poly", -500, -470, 500, 2220, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 650, 185, 870, 405, "x"),
                    ("contact", 650, 655, 870, 875, "x"),
                    ("contact", 650, 1125, 870, 1345, "x"),
                    ("contact", 650, 1595, 870, 1815, "x"),
                    ("m1", 630, 125, 890, 1875, "x"),
                    ("diff", -940, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 940, 2000, "x"),
                    ("poly", -500, -470, 500, -110, "x"),
                    ("contact", -345, -400, -125, -180, "x"),
                    ("contact", 125, -400, 345, -180, "x"),
                    ("m1", -405, -420, 405, -160, "x"),
                    ("tap", -3220, 3290, 3220, 3650, "vss"),
                    ("contact", -2930, 3360, -2710, 3580, "vss"),
                    ("contact", -2460, 3360, -2240, 3580, "vss"),
                    ("contact", -1990, 3360, -1770, 3580, "vss"),
                    ("contact", -1520, 3360, -1300, 3580, "vss"),
                    ("contact", -1050, 3360, -830, 3580, "vss"),
                    ("contact", -580, 3360, -360, 3580, "vss"),
                    ("contact", -110, 3360, 110, 3580, "vss"),
                    ("contact", 360, 3360, 580, 3580, "vss"),
                    ("contact", 830, 3360, 1050, 3580, "vss"),
                    ("contact", 1300, 3360, 1520, 3580, "vss"),
                    ("contact", 1770, 3360, 1990, 3580, "vss"),
                    ("contact", 2240, 3360, 2460, 3580, "vss"),
                    ("contact", 2710, 3360, 2930, 3580, "vss"),
                    ("m1", -3220, 3220, 3220, 3720, "vss"),
                    ("contact", -3150, 4665, -2930, 4885, "vss"),
                    ("contact", -3150, 4195, -2930, 4415, "vss"),
                    ("m1", -3270, 4075, -2810, 5005, "vss"),
                    ("poly", -2780, 3820, -1780, 5670, "a"),
                    ("diff", -2780, 4040, -1780, 5040, ""),
                    ("contact", -1630, 4665, -1410, 4885, "a"),
                    ("contact", -1630, 4195, -1410, 4415, "a"),
                    ("m1", -1750, 4075, -1290, 5005, "a"),
                    ("poly", -1260, 3820, -260, 5670, "a"),
                    ("diff", -1260, 4040, -260, 5040, ""),
                    ("contact", -110, 4665, 110, 4885, "vss"),
                    ("contact", -110, 4195, 110, 4415, "vss"),
                    ("m1", -230, 4075, 230, 5005, "vss"),
                    ("poly", 260, 3820, 1260, 5670, "b"),
                    ("diff", 260, 4040, 1260, 5040, ""),
                    ("contact", 1410, 4665, 1630, 4885, "b"),
                    ("contact", 1410, 4195, 1630, 4415, "b"),
                    ("m1", 1290, 4075, 1750, 5005, "b"),
                    ("poly", 1780, 3820, 2780, 5670, "b"),
                    ("diff", 1780, 4040, 2780, 5040, ""),
                    ("contact", 2930, 4665, 3150, 4885, "vss"),
                    ("contact", 2930, 4195, 3150, 4415, "vss"),
                    ("m1", 2810, 4075, 3270, 5005, "vss"),
                    ("diff", -3220, 4040, -2780, 5040, "vss"),
                    ("diff", -1780, 4040, -1260, 5040, "a"),
                    ("diff", -260, 4040, 260, 5040, "vss"),
                    ("diff", 1260, 4040, 1780, 5040, "b"),
                    ("diff", 2780, 4040, 3220, 5040, "vss"),
                    ("poly", -2780, 5310, -260, 5670, "a"),
                    ("contact", -2570, 5380, -2350, 5600, "a"),
                    ("contact", -2100, 5380, -1880, 5600, "a"),
                    ("contact", -1630, 5380, -1410, 5600, "a"),
                    ("contact", -1160, 5380, -940, 5600, "a"),
                    ("contact", -690, 5380, -470, 5600, "a"),
                    ("m1", -2690, 5260, -350, 5720, "a"),
                    ("poly", 260, 5310, 2780, 5670, "b"),
                    ("contact", 470, 5380, 690, 5600, "b"),
                    ("contact", 940, 5380, 1160, 5600, "b"),
                    ("contact", 1410, 5380, 1630, 5600, "b"),
                    ("contact", 1880, 5380, 2100, 5600, "b"),
                    ("contact", 2350, 5380, 2570, 5600, "b"),
                    ("m1", 350, 5260, 2690, 5720, "b"),
                    ("nplus", -3450, -320, 3450, 2680, ""),
                    ("pplus", -3380, 2680, 3380, 3810, ""),
                    ("nplus", -3450, 3810, 3450, 5360, ""),
                ],
                dummies: &[],
                instances: &[],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("X3", (30000, 20000, 180, false), 1)],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f36393731346461633235363610011a070a0170100318011a070a0171100318011a070a0178100318011a090a037673731003180322790a01700a01710a037673730a0178122c0a02583112126f757465725f3862656165393833346432321a060a016e1201701a0a0a037673731203767373123b0a0258431211706169725f3733366561333432393930321a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1), ("X1", 2)],
            },
            BlockCase {
                module: "0a11706169725f37333665613334323939303210011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322d1010a01610a01620a037673730a01781a330a024d31522d0a01611201611a0376737322037673732a096e6665745f303376333204636f7265380140e80748e807500258011a330a024d32522d0a01621201621a0376737322037673732a096e6665745f303376333204636f7265380140e80748e807500258011a330a024d33522d0a01781201781a0376737322037673732a096e6665745f303376333204636f7265380140d00f48e8075001580122220a200a024d310a024d321a120102030405060708090a0b0c0d0e0f10111222020102",
                blocks: &[],
            },
            BlockCase {
                module: "0a126f757465725f38626561653938333464323210011a070a016e100318011a090a0376737310031803224e0a016e0a036f776e0a03767373123f0a0258331211706169725f3733366561333432393930321a060a016112016e1a080a016212036f776e1a0a0a0376737312037673731a080a017812036f776e",
                blocks: &[("X3", 1)],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &[],
        recorded: &[],
        groups: &[
            Expected::Found {
                group: "X1/X3/M1+M2",
                members: &["X1/X3/M1", "X1/X3/M2"],
                unrelated: true,
                equal: true,
                held: &[
                    (
                        "X1/X3/M1",
                        &["p", "vss"],
                        "X1",
                        "",
                        &[
                            Rect {
                                x0: 30260,
                                y0: 54960,
                                x1: 31260,
                                y1: 55960,
                            },
                            Rect {
                                x0: 31780,
                                y0: 54960,
                                x1: 32780,
                                y1: 55960,
                            },
                        ],
                    ),
                    (
                        "X1/X3/M2",
                        &["X1/own", "vss"],
                        "X1",
                        "",
                        &[
                            Rect {
                                x0: 27220,
                                y0: 54960,
                                x1: 28220,
                                y1: 55960,
                            },
                            Rect {
                                x0: 28740,
                                y0: 54960,
                                x1: 29740,
                                y1: 55960,
                            },
                        ],
                    ),
                ],
            },
            Expected::Found {
                group: "XC/M1+M2",
                members: &["XC/M1", "XC/M2"],
                unrelated: true,
                equal: true,
                held: &[
                    (
                        "XC/M1",
                        &["p", "vss"],
                        "XC",
                        "",
                        &[
                            Rect {
                                x0: 2220,
                                y0: -8040,
                                x1: 3220,
                                y1: -7040,
                            },
                            Rect {
                                x0: 3740,
                                y0: -8040,
                                x1: 4740,
                                y1: -7040,
                            },
                        ],
                    ),
                    (
                        "XC/M2",
                        &["q", "vss"],
                        "XC",
                        "",
                        &[
                            Rect {
                                x0: 5260,
                                y0: -8040,
                                x1: 6260,
                                y1: -7040,
                            },
                            Rect {
                                x0: 6780,
                                y0: -8040,
                                x1: 7780,
                                y1: -7040,
                            },
                        ],
                    ),
                ],
            },
        ],
        fingers: &[("XC/M1", 2), ("XC/M2", 2), ("X1/X3/M1", 2), ("X1/X3/M2", 2)],
    },
    Case {
        name: "parent_sky130A",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[
                    ("XC", (5000, -3000, 0, true), 1),
                    ("X1", (0, 40000, 0, false), 2),
                ],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[
                    ("contact", -725, 65, -555, 235, "vss"),
                    ("contact", -725, 405, -555, 575, "vss"),
                    ("contact", -725, 745, -555, 915, "vss"),
                    ("contact", -725, 1085, -555, 1255, "vss"),
                    ("contact", -725, 1425, -555, 1595, "vss"),
                    ("contact", -725, 1765, -555, 1935, "vss"),
                    ("li", -725, -15, -555, 2015, "vss"),
                    ("mcon", -725, 15, -555, 185, "vss"),
                    ("mcon", -725, 375, -555, 545, "vss"),
                    ("mcon", -725, 735, -555, 905, "vss"),
                    ("mcon", -725, 1095, -555, 1265, "vss"),
                    ("mcon", -725, 1455, -555, 1625, "vss"),
                    ("mcon", -725, 1815, -555, 1985, "vss"),
                    ("m1", -770, -45, -510, 2045, "vss"),
                    ("poly", -500, -455, 500, 2130, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 555, 65, 725, 235, "x"),
                    ("contact", 555, 405, 725, 575, "x"),
                    ("contact", 555, 745, 725, 915, "x"),
                    ("contact", 555, 1085, 725, 1255, "x"),
                    ("contact", 555, 1425, 725, 1595, "x"),
                    ("contact", 555, 1765, 725, 1935, "x"),
                    ("li", 555, -15, 725, 2015, "x"),
                    ("mcon", 555, 15, 725, 185, "x"),
                    ("mcon", 555, 375, 725, 545, "x"),
                    ("mcon", 555, 735, 725, 905, "x"),
                    ("mcon", 555, 1095, 725, 1265, "x"),
                    ("mcon", 555, 1455, 725, 1625, "x"),
                    ("mcon", 555, 1815, 725, 1985, "x"),
                    ("m1", 510, -45, 770, 2045, "x"),
                    ("diff", -765, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 765, 2000, "x"),
                    ("poly", -500, -455, 500, -185, "x"),
                    ("contact", -255, -405, -85, -235, "x"),
                    ("contact", 85, -405, 255, -235, "x"),
                    ("li", -335, -405, 335, -235, "x"),
                    ("mcon", -265, -405, -95, -235, "x"),
                    ("mcon", 95, -405, 265, -235, "x"),
                    ("m1", -325, -450, 325, -190, "x"),
                    ("npc", -355, -505, 355, -135, ""),
                    ("tap", -2685, 3205, 2685, 3375, "vss"),
                    ("contact", -2465, 3205, -2295, 3375, "vss"),
                    ("contact", -2125, 3205, -1955, 3375, "vss"),
                    ("contact", -1785, 3205, -1615, 3375, "vss"),
                    ("contact", -1445, 3205, -1275, 3375, "vss"),
                    ("contact", -1105, 3205, -935, 3375, "vss"),
                    ("contact", -765, 3205, -595, 3375, "vss"),
                    ("contact", -425, 3205, -255, 3375, "vss"),
                    ("contact", -85, 3205, 85, 3375, "vss"),
                    ("contact", 255, 3205, 425, 3375, "vss"),
                    ("contact", 595, 3205, 765, 3375, "vss"),
                    ("contact", 935, 3205, 1105, 3375, "vss"),
                    ("contact", 1275, 3205, 1445, 3375, "vss"),
                    ("contact", 1615, 3205, 1785, 3375, "vss"),
                    ("contact", 1955, 3205, 2125, 3375, "vss"),
                    ("contact", 2295, 3205, 2465, 3375, "vss"),
                    ("li", -2685, 3205, 2685, 3375, "vss"),
                    ("mcon", -2605, 3205, -2435, 3375, "vss"),
                    ("mcon", -2245, 3205, -2075, 3375, "vss"),
                    ("mcon", -1885, 3205, -1715, 3375, "vss"),
                    ("mcon", -1525, 3205, -1355, 3375, "vss"),
                    ("mcon", -1165, 3205, -995, 3375, "vss"),
                    ("mcon", -805, 3205, -635, 3375, "vss"),
                    ("mcon", -445, 3205, -275, 3375, "vss"),
                    ("mcon", -85, 3205, 85, 3375, "vss"),
                    ("mcon", 275, 3205, 445, 3375, "vss"),
                    ("mcon", 635, 3205, 805, 3375, "vss"),
                    ("mcon", 995, 3205, 1165, 3375, "vss"),
                    ("mcon", 1355, 3205, 1525, 3375, "vss"),
                    ("mcon", 1715, 3205, 1885, 3375, "vss"),
                    ("mcon", 2075, 3205, 2245, 3375, "vss"),
                    ("mcon", 2435, 3205, 2605, 3375, "vss"),
                    ("m1", -2685, 3130, 2685, 3450, "vss"),
                    ("contact", -2645, 4400, -2475, 4570, "vss"),
                    ("contact", -2645, 4060, -2475, 4230, "vss"),
                    ("contact", -2645, 3720, -2475, 3890, "vss"),
                    ("li", -2765, 3640, -2355, 4650, "vss"),
                    ("mcon", -2645, 4240, -2475, 4410, "vss"),
                    ("mcon", -2645, 3880, -2475, 4050, "vss"),
                    ("m1", -2690, 3820, -2430, 4470, "vss"),
                    ("poly", -2420, 3515, -1420, 5160, "a"),
                    ("diff", -2420, 3645, -1420, 4645, ""),
                    ("contact", -1365, 4400, -1195, 4570, "a"),
                    ("contact", -1365, 4060, -1195, 4230, "a"),
                    ("contact", -1365, 3720, -1195, 3890, "a"),
                    ("li", -1485, 3640, -1075, 4650, "a"),
                    ("mcon", -1365, 4240, -1195, 4410, "a"),
                    ("mcon", -1365, 3880, -1195, 4050, "a"),
                    ("m1", -1410, 3820, -1150, 4470, "a"),
                    ("poly", -1140, 3515, -140, 5160, "a"),
                    ("diff", -1140, 3645, -140, 4645, ""),
                    ("contact", -85, 4400, 85, 4570, "vss"),
                    ("contact", -85, 4060, 85, 4230, "vss"),
                    ("contact", -85, 3720, 85, 3890, "vss"),
                    ("li", -205, 3640, 205, 4650, "vss"),
                    ("mcon", -85, 4240, 85, 4410, "vss"),
                    ("mcon", -85, 3880, 85, 4050, "vss"),
                    ("m1", -130, 3820, 130, 4470, "vss"),
                    ("poly", 140, 3515, 1140, 5160, "b"),
                    ("diff", 140, 3645, 1140, 4645, ""),
                    ("contact", 1195, 4400, 1365, 4570, "b"),
                    ("contact", 1195, 4060, 1365, 4230, "b"),
                    ("contact", 1195, 3720, 1365, 3890, "b"),
                    ("li", 1075, 3640, 1485, 4650, "b"),
                    ("mcon", 1195, 4240, 1365, 4410, "b"),
                    ("mcon", 1195, 3880, 1365, 4050, "b"),
                    ("m1", 1150, 3820, 1410, 4470, "b"),
                    ("poly", 1420, 3515, 2420, 5160, "b"),
                    ("diff", 1420, 3645, 2420, 4645, ""),
                    ("contact", 2475, 4400, 2645, 4570, "vss"),
                    ("contact", 2475, 4060, 2645, 4230, "vss"),
                    ("contact", 2475, 3720, 2645, 3890, "vss"),
                    ("li", 2355, 3640, 2765, 4650, "vss"),
                    ("mcon", 2475, 4240, 2645, 4410, "vss"),
                    ("mcon", 2475, 3880, 2645, 4050, "vss"),
                    ("m1", 2430, 3820, 2690, 4470, "vss"),
                    ("diff", -2685, 3645, -2420, 4645, "vss"),
                    ("diff", -1420, 3645, -1140, 4645, "a"),
                    ("diff", -140, 3645, 140, 4645, "vss"),
                    ("diff", 1140, 3645, 1420, 4645, "b"),
                    ("diff", 2420, 3645, 2685, 4645, "vss"),
                    ("poly", -2420, 4890, -140, 5160, "a"),
                    ("contact", -2215, 4940, -2045, 5110, "a"),
                    ("contact", -1875, 4940, -1705, 5110, "a"),
                    ("contact", -1535, 4940, -1365, 5110, "a"),
                    ("contact", -1195, 4940, -1025, 5110, "a"),
                    ("contact", -855, 4940, -685, 5110, "a"),
                    ("contact", -515, 4940, -345, 5110, "a"),
                    ("li", -2295, 4820, -265, 5230, "a"),
                    ("mcon", -2085, 4940, -1915, 5110, "a"),
                    ("mcon", -1725, 4940, -1555, 5110, "a"),
                    ("mcon", -1365, 4940, -1195, 5110, "a"),
                    ("mcon", -1005, 4940, -835, 5110, "a"),
                    ("mcon", -645, 4940, -475, 5110, "a"),
                    ("m1", -2145, 4895, -415, 5155, "a"),
                    ("poly", 140, 4890, 2420, 5160, "b"),
                    ("contact", 345, 4940, 515, 5110, "b"),
                    ("contact", 685, 4940, 855, 5110, "b"),
                    ("contact", 1025, 4940, 1195, 5110, "b"),
                    ("contact", 1365, 4940, 1535, 5110, "b"),
                    ("contact", 1705, 4940, 1875, 5110, "b"),
                    ("contact", 2045, 4940, 2215, 5110, "b"),
                    ("li", 265, 4820, 2295, 5230, "b"),
                    ("mcon", 475, 4940, 645, 5110, "b"),
                    ("mcon", 835, 4940, 1005, 5110, "b"),
                    ("mcon", 1195, 4940, 1365, 5110, "b"),
                    ("mcon", 1555, 4940, 1725, 5110, "b"),
                    ("mcon", 1915, 4940, 2085, 5110, "b"),
                    ("m1", 415, 4895, 2145, 5155, "b"),
                    ("npc", -2315, 4840, 2315, 5210, ""),
                    ("nplus", -2810, -125, 2810, 2600, ""),
                    ("pplus", -2810, 2600, 2810, 3510, ""),
                    ("nplus", -2810, 3510, 2810, 4770, ""),
                ],
                dummies: &[],
                instances: &[],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("X3", (30000, 20000, 180, false), 1)],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f38613366646264346531663310011a070a0170100318011a070a0171100318011a070a0178100318011a090a037673731003180322790a01700a01710a037673730a0178122c0a02583112126f757465725f6233393734373636636133651a060a016e1201701a0a0a037673731203767373123b0a0258431211706169725f3533643533333837656363351a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1), ("X1", 2)],
            },
            BlockCase {
                module: "0a11706169725f35336435333338376563633510011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322fb010a01610a01620a037673730a01781a410a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d32523b0a01621201621a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d33523b0a01781201781a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140d00f48e8075001580122220a200a024d310a024d321a120102030405060708090a0b0c0d0e0f10111222020102",
                blocks: &[],
            },
            BlockCase {
                module: "0a126f757465725f62333937343736366361336510011a070a016e100318011a090a0376737310031803224e0a016e0a036f776e0a03767373123f0a0258331211706169725f3533643533333837656363351a060a016112016e1a080a016212036f776e1a0a0a0376737312037673731a080a017812036f776e",
                blocks: &[("X3", 1)],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &[],
        recorded: &[],
        groups: &[
            Expected::Found {
                group: "X1/X3/M1+M2",
                members: &["X1/X3/M1", "X1/X3/M2"],
                unrelated: true,
                equal: true,
                held: &[
                    (
                        "X1/X3/M1",
                        &["p", "vss"],
                        "X1",
                        "",
                        &[
                            Rect {
                                x0: 30140,
                                y0: 55355,
                                x1: 31140,
                                y1: 56355,
                            },
                            Rect {
                                x0: 31420,
                                y0: 55355,
                                x1: 32420,
                                y1: 56355,
                            },
                        ],
                    ),
                    (
                        "X1/X3/M2",
                        &["X1/own", "vss"],
                        "X1",
                        "",
                        &[
                            Rect {
                                x0: 27580,
                                y0: 55355,
                                x1: 28580,
                                y1: 56355,
                            },
                            Rect {
                                x0: 28860,
                                y0: 55355,
                                x1: 29860,
                                y1: 56355,
                            },
                        ],
                    ),
                ],
            },
            Expected::Found {
                group: "XC/M1+M2",
                members: &["XC/M1", "XC/M2"],
                unrelated: true,
                equal: true,
                held: &[
                    (
                        "XC/M1",
                        &["p", "vss"],
                        "XC",
                        "",
                        &[
                            Rect {
                                x0: 2580,
                                y0: -7645,
                                x1: 3580,
                                y1: -6645,
                            },
                            Rect {
                                x0: 3860,
                                y0: -7645,
                                x1: 4860,
                                y1: -6645,
                            },
                        ],
                    ),
                    (
                        "XC/M2",
                        &["q", "vss"],
                        "XC",
                        "",
                        &[
                            Rect {
                                x0: 5140,
                                y0: -7645,
                                x1: 6140,
                                y1: -6645,
                            },
                            Rect {
                                x0: 6420,
                                y0: -7645,
                                x1: 7420,
                                y1: -6645,
                            },
                        ],
                    ),
                ],
            },
        ],
        fingers: &[("XC/M1", 2), ("XC/M2", 2), ("X1/X3/M1", 2), ("X1/X3/M2", 2)],
    },
    Case {
        name: "turned_90",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("XC", (3000, 0, 90, false), 1)],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[
                    ("contact", -725, 65, -555, 235, "vss"),
                    ("contact", -725, 405, -555, 575, "vss"),
                    ("contact", -725, 745, -555, 915, "vss"),
                    ("contact", -725, 1085, -555, 1255, "vss"),
                    ("contact", -725, 1425, -555, 1595, "vss"),
                    ("contact", -725, 1765, -555, 1935, "vss"),
                    ("li", -725, -15, -555, 2015, "vss"),
                    ("mcon", -725, 15, -555, 185, "vss"),
                    ("mcon", -725, 375, -555, 545, "vss"),
                    ("mcon", -725, 735, -555, 905, "vss"),
                    ("mcon", -725, 1095, -555, 1265, "vss"),
                    ("mcon", -725, 1455, -555, 1625, "vss"),
                    ("mcon", -725, 1815, -555, 1985, "vss"),
                    ("m1", -770, -45, -510, 2045, "vss"),
                    ("poly", -500, -455, 500, 2130, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 555, 65, 725, 235, "x"),
                    ("contact", 555, 405, 725, 575, "x"),
                    ("contact", 555, 745, 725, 915, "x"),
                    ("contact", 555, 1085, 725, 1255, "x"),
                    ("contact", 555, 1425, 725, 1595, "x"),
                    ("contact", 555, 1765, 725, 1935, "x"),
                    ("li", 555, -15, 725, 2015, "x"),
                    ("mcon", 555, 15, 725, 185, "x"),
                    ("mcon", 555, 375, 725, 545, "x"),
                    ("mcon", 555, 735, 725, 905, "x"),
                    ("mcon", 555, 1095, 725, 1265, "x"),
                    ("mcon", 555, 1455, 725, 1625, "x"),
                    ("mcon", 555, 1815, 725, 1985, "x"),
                    ("m1", 510, -45, 770, 2045, "x"),
                    ("diff", -765, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 765, 2000, "x"),
                    ("poly", -500, -455, 500, -185, "x"),
                    ("contact", -255, -405, -85, -235, "x"),
                    ("contact", 85, -405, 255, -235, "x"),
                    ("li", -335, -405, 335, -235, "x"),
                    ("mcon", -265, -405, -95, -235, "x"),
                    ("mcon", 95, -405, 265, -235, "x"),
                    ("m1", -325, -450, 325, -190, "x"),
                    ("npc", -355, -505, 355, -135, ""),
                    ("tap", -2685, 3205, 2685, 3375, "vss"),
                    ("contact", -2465, 3205, -2295, 3375, "vss"),
                    ("contact", -2125, 3205, -1955, 3375, "vss"),
                    ("contact", -1785, 3205, -1615, 3375, "vss"),
                    ("contact", -1445, 3205, -1275, 3375, "vss"),
                    ("contact", -1105, 3205, -935, 3375, "vss"),
                    ("contact", -765, 3205, -595, 3375, "vss"),
                    ("contact", -425, 3205, -255, 3375, "vss"),
                    ("contact", -85, 3205, 85, 3375, "vss"),
                    ("contact", 255, 3205, 425, 3375, "vss"),
                    ("contact", 595, 3205, 765, 3375, "vss"),
                    ("contact", 935, 3205, 1105, 3375, "vss"),
                    ("contact", 1275, 3205, 1445, 3375, "vss"),
                    ("contact", 1615, 3205, 1785, 3375, "vss"),
                    ("contact", 1955, 3205, 2125, 3375, "vss"),
                    ("contact", 2295, 3205, 2465, 3375, "vss"),
                    ("li", -2685, 3205, 2685, 3375, "vss"),
                    ("mcon", -2605, 3205, -2435, 3375, "vss"),
                    ("mcon", -2245, 3205, -2075, 3375, "vss"),
                    ("mcon", -1885, 3205, -1715, 3375, "vss"),
                    ("mcon", -1525, 3205, -1355, 3375, "vss"),
                    ("mcon", -1165, 3205, -995, 3375, "vss"),
                    ("mcon", -805, 3205, -635, 3375, "vss"),
                    ("mcon", -445, 3205, -275, 3375, "vss"),
                    ("mcon", -85, 3205, 85, 3375, "vss"),
                    ("mcon", 275, 3205, 445, 3375, "vss"),
                    ("mcon", 635, 3205, 805, 3375, "vss"),
                    ("mcon", 995, 3205, 1165, 3375, "vss"),
                    ("mcon", 1355, 3205, 1525, 3375, "vss"),
                    ("mcon", 1715, 3205, 1885, 3375, "vss"),
                    ("mcon", 2075, 3205, 2245, 3375, "vss"),
                    ("mcon", 2435, 3205, 2605, 3375, "vss"),
                    ("m1", -2685, 3130, 2685, 3450, "vss"),
                    ("contact", -2645, 4400, -2475, 4570, "vss"),
                    ("contact", -2645, 4060, -2475, 4230, "vss"),
                    ("contact", -2645, 3720, -2475, 3890, "vss"),
                    ("li", -2765, 3640, -2355, 4650, "vss"),
                    ("mcon", -2645, 4240, -2475, 4410, "vss"),
                    ("mcon", -2645, 3880, -2475, 4050, "vss"),
                    ("m1", -2690, 3820, -2430, 4470, "vss"),
                    ("poly", -2420, 3515, -1420, 5160, "a"),
                    ("diff", -2420, 3645, -1420, 4645, ""),
                    ("contact", -1365, 4400, -1195, 4570, "a"),
                    ("contact", -1365, 4060, -1195, 4230, "a"),
                    ("contact", -1365, 3720, -1195, 3890, "a"),
                    ("li", -1485, 3640, -1075, 4650, "a"),
                    ("mcon", -1365, 4240, -1195, 4410, "a"),
                    ("mcon", -1365, 3880, -1195, 4050, "a"),
                    ("m1", -1410, 3820, -1150, 4470, "a"),
                    ("poly", -1140, 3515, -140, 5160, "a"),
                    ("diff", -1140, 3645, -140, 4645, ""),
                    ("contact", -85, 4400, 85, 4570, "vss"),
                    ("contact", -85, 4060, 85, 4230, "vss"),
                    ("contact", -85, 3720, 85, 3890, "vss"),
                    ("li", -205, 3640, 205, 4650, "vss"),
                    ("mcon", -85, 4240, 85, 4410, "vss"),
                    ("mcon", -85, 3880, 85, 4050, "vss"),
                    ("m1", -130, 3820, 130, 4470, "vss"),
                    ("poly", 140, 3515, 1140, 5160, "b"),
                    ("diff", 140, 3645, 1140, 4645, ""),
                    ("contact", 1195, 4400, 1365, 4570, "b"),
                    ("contact", 1195, 4060, 1365, 4230, "b"),
                    ("contact", 1195, 3720, 1365, 3890, "b"),
                    ("li", 1075, 3640, 1485, 4650, "b"),
                    ("mcon", 1195, 4240, 1365, 4410, "b"),
                    ("mcon", 1195, 3880, 1365, 4050, "b"),
                    ("m1", 1150, 3820, 1410, 4470, "b"),
                    ("poly", 1420, 3515, 2420, 5160, "b"),
                    ("diff", 1420, 3645, 2420, 4645, ""),
                    ("contact", 2475, 4400, 2645, 4570, "vss"),
                    ("contact", 2475, 4060, 2645, 4230, "vss"),
                    ("contact", 2475, 3720, 2645, 3890, "vss"),
                    ("li", 2355, 3640, 2765, 4650, "vss"),
                    ("mcon", 2475, 4240, 2645, 4410, "vss"),
                    ("mcon", 2475, 3880, 2645, 4050, "vss"),
                    ("m1", 2430, 3820, 2690, 4470, "vss"),
                    ("diff", -2685, 3645, -2420, 4645, "vss"),
                    ("diff", -1420, 3645, -1140, 4645, "a"),
                    ("diff", -140, 3645, 140, 4645, "vss"),
                    ("diff", 1140, 3645, 1420, 4645, "b"),
                    ("diff", 2420, 3645, 2685, 4645, "vss"),
                    ("poly", -2420, 4890, -140, 5160, "a"),
                    ("contact", -2215, 4940, -2045, 5110, "a"),
                    ("contact", -1875, 4940, -1705, 5110, "a"),
                    ("contact", -1535, 4940, -1365, 5110, "a"),
                    ("contact", -1195, 4940, -1025, 5110, "a"),
                    ("contact", -855, 4940, -685, 5110, "a"),
                    ("contact", -515, 4940, -345, 5110, "a"),
                    ("li", -2295, 4820, -265, 5230, "a"),
                    ("mcon", -2085, 4940, -1915, 5110, "a"),
                    ("mcon", -1725, 4940, -1555, 5110, "a"),
                    ("mcon", -1365, 4940, -1195, 5110, "a"),
                    ("mcon", -1005, 4940, -835, 5110, "a"),
                    ("mcon", -645, 4940, -475, 5110, "a"),
                    ("m1", -2145, 4895, -415, 5155, "a"),
                    ("poly", 140, 4890, 2420, 5160, "b"),
                    ("contact", 345, 4940, 515, 5110, "b"),
                    ("contact", 685, 4940, 855, 5110, "b"),
                    ("contact", 1025, 4940, 1195, 5110, "b"),
                    ("contact", 1365, 4940, 1535, 5110, "b"),
                    ("contact", 1705, 4940, 1875, 5110, "b"),
                    ("contact", 2045, 4940, 2215, 5110, "b"),
                    ("li", 265, 4820, 2295, 5230, "b"),
                    ("mcon", 475, 4940, 645, 5110, "b"),
                    ("mcon", 835, 4940, 1005, 5110, "b"),
                    ("mcon", 1195, 4940, 1365, 5110, "b"),
                    ("mcon", 1555, 4940, 1725, 5110, "b"),
                    ("mcon", 1915, 4940, 2085, 5110, "b"),
                    ("m1", 415, 4895, 2145, 5155, "b"),
                    ("npc", -2315, 4840, 2315, 5210, ""),
                    ("nplus", -2810, -125, 2810, 2600, ""),
                    ("pplus", -2810, 2600, 2810, 3510, ""),
                    ("nplus", -2810, 3510, 2810, 4770, ""),
                ],
                dummies: &[],
                instances: &[],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f38613366646264346531663310011a070a0170100318011a070a0171100318011a070a0178100318011a090a037673731003180322790a01700a01710a037673730a0178122c0a02583112126f757465725f6233393734373636636133651a060a016e1201701a0a0a037673731203767373123b0a0258431211706169725f3533643533333837656363351a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1), ("X1", 2)],
            },
            BlockCase {
                module: "0a11706169725f35336435333338376563633510011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322fb010a01610a01620a037673730a01781a410a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d32523b0a01621201621a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d33523b0a01781201781a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140d00f48e8075001580122220a200a024d310a024d321a120102030405060708090a0b0c0d0e0f10111222020102",
                blocks: &[],
            },
            BlockCase {
                module: "0a126f757465725f62333937343736366361336510011a070a016e100318011a090a0376737310031803224e0a016e0a036f776e0a03767373123f0a0258331211706169725f3533643533333837656363351a060a016112016e1a080a016212036f776e1a0a0a0376737312037673731a080a017812036f776e",
                blocks: &[("X3", 1)],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &[],
        recorded: &[],
        groups: &[Expected::Found {
            group: "XC/M1+M2",
            members: &["XC/M1", "XC/M2"],
            unrelated: true,
            equal: true,
            held: &[
                (
                    "XC/M1",
                    &["p", "vss"],
                    "XC",
                    "",
                    &[
                        Rect {
                            x0: -1645,
                            y0: -2420,
                            x1: -645,
                            y1: -1420,
                        },
                        Rect {
                            x0: -1645,
                            y0: -1140,
                            x1: -645,
                            y1: -140,
                        },
                    ],
                ),
                (
                    "XC/M2",
                    &["q", "vss"],
                    "XC",
                    "",
                    &[
                        Rect {
                            x0: -1645,
                            y0: 140,
                            x1: -645,
                            y1: 1140,
                        },
                        Rect {
                            x0: -1645,
                            y0: 1420,
                            x1: -645,
                            y1: 2420,
                        },
                    ],
                ),
            ],
        }],
        fingers: &[("XC/M1", 2), ("XC/M2", 2)],
    },
    Case {
        name: "turned_270",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("XC", (3000, 0, 270, false), 1)],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[
                    ("contact", -725, 65, -555, 235, "vss"),
                    ("contact", -725, 405, -555, 575, "vss"),
                    ("contact", -725, 745, -555, 915, "vss"),
                    ("contact", -725, 1085, -555, 1255, "vss"),
                    ("contact", -725, 1425, -555, 1595, "vss"),
                    ("contact", -725, 1765, -555, 1935, "vss"),
                    ("li", -725, -15, -555, 2015, "vss"),
                    ("mcon", -725, 15, -555, 185, "vss"),
                    ("mcon", -725, 375, -555, 545, "vss"),
                    ("mcon", -725, 735, -555, 905, "vss"),
                    ("mcon", -725, 1095, -555, 1265, "vss"),
                    ("mcon", -725, 1455, -555, 1625, "vss"),
                    ("mcon", -725, 1815, -555, 1985, "vss"),
                    ("m1", -770, -45, -510, 2045, "vss"),
                    ("poly", -500, -455, 500, 2130, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 555, 65, 725, 235, "x"),
                    ("contact", 555, 405, 725, 575, "x"),
                    ("contact", 555, 745, 725, 915, "x"),
                    ("contact", 555, 1085, 725, 1255, "x"),
                    ("contact", 555, 1425, 725, 1595, "x"),
                    ("contact", 555, 1765, 725, 1935, "x"),
                    ("li", 555, -15, 725, 2015, "x"),
                    ("mcon", 555, 15, 725, 185, "x"),
                    ("mcon", 555, 375, 725, 545, "x"),
                    ("mcon", 555, 735, 725, 905, "x"),
                    ("mcon", 555, 1095, 725, 1265, "x"),
                    ("mcon", 555, 1455, 725, 1625, "x"),
                    ("mcon", 555, 1815, 725, 1985, "x"),
                    ("m1", 510, -45, 770, 2045, "x"),
                    ("diff", -765, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 765, 2000, "x"),
                    ("poly", -500, -455, 500, -185, "x"),
                    ("contact", -255, -405, -85, -235, "x"),
                    ("contact", 85, -405, 255, -235, "x"),
                    ("li", -335, -405, 335, -235, "x"),
                    ("mcon", -265, -405, -95, -235, "x"),
                    ("mcon", 95, -405, 265, -235, "x"),
                    ("m1", -325, -450, 325, -190, "x"),
                    ("npc", -355, -505, 355, -135, ""),
                    ("tap", -2685, 3205, 2685, 3375, "vss"),
                    ("contact", -2465, 3205, -2295, 3375, "vss"),
                    ("contact", -2125, 3205, -1955, 3375, "vss"),
                    ("contact", -1785, 3205, -1615, 3375, "vss"),
                    ("contact", -1445, 3205, -1275, 3375, "vss"),
                    ("contact", -1105, 3205, -935, 3375, "vss"),
                    ("contact", -765, 3205, -595, 3375, "vss"),
                    ("contact", -425, 3205, -255, 3375, "vss"),
                    ("contact", -85, 3205, 85, 3375, "vss"),
                    ("contact", 255, 3205, 425, 3375, "vss"),
                    ("contact", 595, 3205, 765, 3375, "vss"),
                    ("contact", 935, 3205, 1105, 3375, "vss"),
                    ("contact", 1275, 3205, 1445, 3375, "vss"),
                    ("contact", 1615, 3205, 1785, 3375, "vss"),
                    ("contact", 1955, 3205, 2125, 3375, "vss"),
                    ("contact", 2295, 3205, 2465, 3375, "vss"),
                    ("li", -2685, 3205, 2685, 3375, "vss"),
                    ("mcon", -2605, 3205, -2435, 3375, "vss"),
                    ("mcon", -2245, 3205, -2075, 3375, "vss"),
                    ("mcon", -1885, 3205, -1715, 3375, "vss"),
                    ("mcon", -1525, 3205, -1355, 3375, "vss"),
                    ("mcon", -1165, 3205, -995, 3375, "vss"),
                    ("mcon", -805, 3205, -635, 3375, "vss"),
                    ("mcon", -445, 3205, -275, 3375, "vss"),
                    ("mcon", -85, 3205, 85, 3375, "vss"),
                    ("mcon", 275, 3205, 445, 3375, "vss"),
                    ("mcon", 635, 3205, 805, 3375, "vss"),
                    ("mcon", 995, 3205, 1165, 3375, "vss"),
                    ("mcon", 1355, 3205, 1525, 3375, "vss"),
                    ("mcon", 1715, 3205, 1885, 3375, "vss"),
                    ("mcon", 2075, 3205, 2245, 3375, "vss"),
                    ("mcon", 2435, 3205, 2605, 3375, "vss"),
                    ("m1", -2685, 3130, 2685, 3450, "vss"),
                    ("contact", -2645, 4400, -2475, 4570, "vss"),
                    ("contact", -2645, 4060, -2475, 4230, "vss"),
                    ("contact", -2645, 3720, -2475, 3890, "vss"),
                    ("li", -2765, 3640, -2355, 4650, "vss"),
                    ("mcon", -2645, 4240, -2475, 4410, "vss"),
                    ("mcon", -2645, 3880, -2475, 4050, "vss"),
                    ("m1", -2690, 3820, -2430, 4470, "vss"),
                    ("poly", -2420, 3515, -1420, 5160, "a"),
                    ("diff", -2420, 3645, -1420, 4645, ""),
                    ("contact", -1365, 4400, -1195, 4570, "a"),
                    ("contact", -1365, 4060, -1195, 4230, "a"),
                    ("contact", -1365, 3720, -1195, 3890, "a"),
                    ("li", -1485, 3640, -1075, 4650, "a"),
                    ("mcon", -1365, 4240, -1195, 4410, "a"),
                    ("mcon", -1365, 3880, -1195, 4050, "a"),
                    ("m1", -1410, 3820, -1150, 4470, "a"),
                    ("poly", -1140, 3515, -140, 5160, "a"),
                    ("diff", -1140, 3645, -140, 4645, ""),
                    ("contact", -85, 4400, 85, 4570, "vss"),
                    ("contact", -85, 4060, 85, 4230, "vss"),
                    ("contact", -85, 3720, 85, 3890, "vss"),
                    ("li", -205, 3640, 205, 4650, "vss"),
                    ("mcon", -85, 4240, 85, 4410, "vss"),
                    ("mcon", -85, 3880, 85, 4050, "vss"),
                    ("m1", -130, 3820, 130, 4470, "vss"),
                    ("poly", 140, 3515, 1140, 5160, "b"),
                    ("diff", 140, 3645, 1140, 4645, ""),
                    ("contact", 1195, 4400, 1365, 4570, "b"),
                    ("contact", 1195, 4060, 1365, 4230, "b"),
                    ("contact", 1195, 3720, 1365, 3890, "b"),
                    ("li", 1075, 3640, 1485, 4650, "b"),
                    ("mcon", 1195, 4240, 1365, 4410, "b"),
                    ("mcon", 1195, 3880, 1365, 4050, "b"),
                    ("m1", 1150, 3820, 1410, 4470, "b"),
                    ("poly", 1420, 3515, 2420, 5160, "b"),
                    ("diff", 1420, 3645, 2420, 4645, ""),
                    ("contact", 2475, 4400, 2645, 4570, "vss"),
                    ("contact", 2475, 4060, 2645, 4230, "vss"),
                    ("contact", 2475, 3720, 2645, 3890, "vss"),
                    ("li", 2355, 3640, 2765, 4650, "vss"),
                    ("mcon", 2475, 4240, 2645, 4410, "vss"),
                    ("mcon", 2475, 3880, 2645, 4050, "vss"),
                    ("m1", 2430, 3820, 2690, 4470, "vss"),
                    ("diff", -2685, 3645, -2420, 4645, "vss"),
                    ("diff", -1420, 3645, -1140, 4645, "a"),
                    ("diff", -140, 3645, 140, 4645, "vss"),
                    ("diff", 1140, 3645, 1420, 4645, "b"),
                    ("diff", 2420, 3645, 2685, 4645, "vss"),
                    ("poly", -2420, 4890, -140, 5160, "a"),
                    ("contact", -2215, 4940, -2045, 5110, "a"),
                    ("contact", -1875, 4940, -1705, 5110, "a"),
                    ("contact", -1535, 4940, -1365, 5110, "a"),
                    ("contact", -1195, 4940, -1025, 5110, "a"),
                    ("contact", -855, 4940, -685, 5110, "a"),
                    ("contact", -515, 4940, -345, 5110, "a"),
                    ("li", -2295, 4820, -265, 5230, "a"),
                    ("mcon", -2085, 4940, -1915, 5110, "a"),
                    ("mcon", -1725, 4940, -1555, 5110, "a"),
                    ("mcon", -1365, 4940, -1195, 5110, "a"),
                    ("mcon", -1005, 4940, -835, 5110, "a"),
                    ("mcon", -645, 4940, -475, 5110, "a"),
                    ("m1", -2145, 4895, -415, 5155, "a"),
                    ("poly", 140, 4890, 2420, 5160, "b"),
                    ("contact", 345, 4940, 515, 5110, "b"),
                    ("contact", 685, 4940, 855, 5110, "b"),
                    ("contact", 1025, 4940, 1195, 5110, "b"),
                    ("contact", 1365, 4940, 1535, 5110, "b"),
                    ("contact", 1705, 4940, 1875, 5110, "b"),
                    ("contact", 2045, 4940, 2215, 5110, "b"),
                    ("li", 265, 4820, 2295, 5230, "b"),
                    ("mcon", 475, 4940, 645, 5110, "b"),
                    ("mcon", 835, 4940, 1005, 5110, "b"),
                    ("mcon", 1195, 4940, 1365, 5110, "b"),
                    ("mcon", 1555, 4940, 1725, 5110, "b"),
                    ("mcon", 1915, 4940, 2085, 5110, "b"),
                    ("m1", 415, 4895, 2145, 5155, "b"),
                    ("npc", -2315, 4840, 2315, 5210, ""),
                    ("nplus", -2810, -125, 2810, 2600, ""),
                    ("pplus", -2810, 2600, 2810, 3510, ""),
                    ("nplus", -2810, 3510, 2810, 4770, ""),
                ],
                dummies: &[],
                instances: &[],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f38613366646264346531663310011a070a0170100318011a070a0171100318011a070a0178100318011a090a037673731003180322790a01700a01710a037673730a0178122c0a02583112126f757465725f6233393734373636636133651a060a016e1201701a0a0a037673731203767373123b0a0258431211706169725f3533643533333837656363351a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1), ("X1", 2)],
            },
            BlockCase {
                module: "0a11706169725f35336435333338376563633510011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322fb010a01610a01620a037673730a01781a410a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d32523b0a01621201621a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d33523b0a01781201781a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140d00f48e8075001580122220a200a024d310a024d321a120102030405060708090a0b0c0d0e0f10111222020102",
                blocks: &[],
            },
            BlockCase {
                module: "0a126f757465725f62333937343736366361336510011a070a016e100318011a090a0376737310031803224e0a016e0a036f776e0a03767373123f0a0258331211706169725f3533643533333837656363351a060a016112016e1a080a016212036f776e1a0a0a0376737312037673731a080a017812036f776e",
                blocks: &[("X3", 1)],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &[],
        recorded: &[],
        groups: &[Expected::Found {
            group: "XC/M1+M2",
            members: &["XC/M1", "XC/M2"],
            unrelated: true,
            equal: true,
            held: &[
                (
                    "XC/M1",
                    &["p", "vss"],
                    "XC",
                    "",
                    &[
                        Rect {
                            x0: 6645,
                            y0: 140,
                            x1: 7645,
                            y1: 1140,
                        },
                        Rect {
                            x0: 6645,
                            y0: 1420,
                            x1: 7645,
                            y1: 2420,
                        },
                    ],
                ),
                (
                    "XC/M2",
                    &["q", "vss"],
                    "XC",
                    "",
                    &[
                        Rect {
                            x0: 6645,
                            y0: -2420,
                            x1: 7645,
                            y1: -1420,
                        },
                        Rect {
                            x0: 6645,
                            y0: -1140,
                            x1: 7645,
                            y1: -140,
                        },
                    ],
                ),
            ],
        }],
        fingers: &[("XC/M1", 2), ("XC/M2", 2)],
    },
    Case {
        name: "fill_beside",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[
                    ("XC", (5000, -3000, 0, true), 1),
                    ("X1", (0, 40000, 0, false), 2),
                    ("FILL", (0, 0, 0, false), 3),
                ],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[
                    ("contact", -725, 65, -555, 235, "vss"),
                    ("contact", -725, 405, -555, 575, "vss"),
                    ("contact", -725, 745, -555, 915, "vss"),
                    ("contact", -725, 1085, -555, 1255, "vss"),
                    ("contact", -725, 1425, -555, 1595, "vss"),
                    ("contact", -725, 1765, -555, 1935, "vss"),
                    ("li", -725, -15, -555, 2015, "vss"),
                    ("mcon", -725, 15, -555, 185, "vss"),
                    ("mcon", -725, 375, -555, 545, "vss"),
                    ("mcon", -725, 735, -555, 905, "vss"),
                    ("mcon", -725, 1095, -555, 1265, "vss"),
                    ("mcon", -725, 1455, -555, 1625, "vss"),
                    ("mcon", -725, 1815, -555, 1985, "vss"),
                    ("m1", -770, -45, -510, 2045, "vss"),
                    ("poly", -500, -455, 500, 2130, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 555, 65, 725, 235, "x"),
                    ("contact", 555, 405, 725, 575, "x"),
                    ("contact", 555, 745, 725, 915, "x"),
                    ("contact", 555, 1085, 725, 1255, "x"),
                    ("contact", 555, 1425, 725, 1595, "x"),
                    ("contact", 555, 1765, 725, 1935, "x"),
                    ("li", 555, -15, 725, 2015, "x"),
                    ("mcon", 555, 15, 725, 185, "x"),
                    ("mcon", 555, 375, 725, 545, "x"),
                    ("mcon", 555, 735, 725, 905, "x"),
                    ("mcon", 555, 1095, 725, 1265, "x"),
                    ("mcon", 555, 1455, 725, 1625, "x"),
                    ("mcon", 555, 1815, 725, 1985, "x"),
                    ("m1", 510, -45, 770, 2045, "x"),
                    ("diff", -765, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 765, 2000, "x"),
                    ("poly", -500, -455, 500, -185, "x"),
                    ("contact", -255, -405, -85, -235, "x"),
                    ("contact", 85, -405, 255, -235, "x"),
                    ("li", -335, -405, 335, -235, "x"),
                    ("mcon", -265, -405, -95, -235, "x"),
                    ("mcon", 95, -405, 265, -235, "x"),
                    ("m1", -325, -450, 325, -190, "x"),
                    ("npc", -355, -505, 355, -135, ""),
                    ("tap", -2685, 3205, 2685, 3375, "vss"),
                    ("contact", -2465, 3205, -2295, 3375, "vss"),
                    ("contact", -2125, 3205, -1955, 3375, "vss"),
                    ("contact", -1785, 3205, -1615, 3375, "vss"),
                    ("contact", -1445, 3205, -1275, 3375, "vss"),
                    ("contact", -1105, 3205, -935, 3375, "vss"),
                    ("contact", -765, 3205, -595, 3375, "vss"),
                    ("contact", -425, 3205, -255, 3375, "vss"),
                    ("contact", -85, 3205, 85, 3375, "vss"),
                    ("contact", 255, 3205, 425, 3375, "vss"),
                    ("contact", 595, 3205, 765, 3375, "vss"),
                    ("contact", 935, 3205, 1105, 3375, "vss"),
                    ("contact", 1275, 3205, 1445, 3375, "vss"),
                    ("contact", 1615, 3205, 1785, 3375, "vss"),
                    ("contact", 1955, 3205, 2125, 3375, "vss"),
                    ("contact", 2295, 3205, 2465, 3375, "vss"),
                    ("li", -2685, 3205, 2685, 3375, "vss"),
                    ("mcon", -2605, 3205, -2435, 3375, "vss"),
                    ("mcon", -2245, 3205, -2075, 3375, "vss"),
                    ("mcon", -1885, 3205, -1715, 3375, "vss"),
                    ("mcon", -1525, 3205, -1355, 3375, "vss"),
                    ("mcon", -1165, 3205, -995, 3375, "vss"),
                    ("mcon", -805, 3205, -635, 3375, "vss"),
                    ("mcon", -445, 3205, -275, 3375, "vss"),
                    ("mcon", -85, 3205, 85, 3375, "vss"),
                    ("mcon", 275, 3205, 445, 3375, "vss"),
                    ("mcon", 635, 3205, 805, 3375, "vss"),
                    ("mcon", 995, 3205, 1165, 3375, "vss"),
                    ("mcon", 1355, 3205, 1525, 3375, "vss"),
                    ("mcon", 1715, 3205, 1885, 3375, "vss"),
                    ("mcon", 2075, 3205, 2245, 3375, "vss"),
                    ("mcon", 2435, 3205, 2605, 3375, "vss"),
                    ("m1", -2685, 3130, 2685, 3450, "vss"),
                    ("contact", -2645, 4400, -2475, 4570, "vss"),
                    ("contact", -2645, 4060, -2475, 4230, "vss"),
                    ("contact", -2645, 3720, -2475, 3890, "vss"),
                    ("li", -2765, 3640, -2355, 4650, "vss"),
                    ("mcon", -2645, 4240, -2475, 4410, "vss"),
                    ("mcon", -2645, 3880, -2475, 4050, "vss"),
                    ("m1", -2690, 3820, -2430, 4470, "vss"),
                    ("poly", -2420, 3515, -1420, 5160, "a"),
                    ("diff", -2420, 3645, -1420, 4645, ""),
                    ("contact", -1365, 4400, -1195, 4570, "a"),
                    ("contact", -1365, 4060, -1195, 4230, "a"),
                    ("contact", -1365, 3720, -1195, 3890, "a"),
                    ("li", -1485, 3640, -1075, 4650, "a"),
                    ("mcon", -1365, 4240, -1195, 4410, "a"),
                    ("mcon", -1365, 3880, -1195, 4050, "a"),
                    ("m1", -1410, 3820, -1150, 4470, "a"),
                    ("poly", -1140, 3515, -140, 5160, "a"),
                    ("diff", -1140, 3645, -140, 4645, ""),
                    ("contact", -85, 4400, 85, 4570, "vss"),
                    ("contact", -85, 4060, 85, 4230, "vss"),
                    ("contact", -85, 3720, 85, 3890, "vss"),
                    ("li", -205, 3640, 205, 4650, "vss"),
                    ("mcon", -85, 4240, 85, 4410, "vss"),
                    ("mcon", -85, 3880, 85, 4050, "vss"),
                    ("m1", -130, 3820, 130, 4470, "vss"),
                    ("poly", 140, 3515, 1140, 5160, "b"),
                    ("diff", 140, 3645, 1140, 4645, ""),
                    ("contact", 1195, 4400, 1365, 4570, "b"),
                    ("contact", 1195, 4060, 1365, 4230, "b"),
                    ("contact", 1195, 3720, 1365, 3890, "b"),
                    ("li", 1075, 3640, 1485, 4650, "b"),
                    ("mcon", 1195, 4240, 1365, 4410, "b"),
                    ("mcon", 1195, 3880, 1365, 4050, "b"),
                    ("m1", 1150, 3820, 1410, 4470, "b"),
                    ("poly", 1420, 3515, 2420, 5160, "b"),
                    ("diff", 1420, 3645, 2420, 4645, ""),
                    ("contact", 2475, 4400, 2645, 4570, "vss"),
                    ("contact", 2475, 4060, 2645, 4230, "vss"),
                    ("contact", 2475, 3720, 2645, 3890, "vss"),
                    ("li", 2355, 3640, 2765, 4650, "vss"),
                    ("mcon", 2475, 4240, 2645, 4410, "vss"),
                    ("mcon", 2475, 3880, 2645, 4050, "vss"),
                    ("m1", 2430, 3820, 2690, 4470, "vss"),
                    ("diff", -2685, 3645, -2420, 4645, "vss"),
                    ("diff", -1420, 3645, -1140, 4645, "a"),
                    ("diff", -140, 3645, 140, 4645, "vss"),
                    ("diff", 1140, 3645, 1420, 4645, "b"),
                    ("diff", 2420, 3645, 2685, 4645, "vss"),
                    ("poly", -2420, 4890, -140, 5160, "a"),
                    ("contact", -2215, 4940, -2045, 5110, "a"),
                    ("contact", -1875, 4940, -1705, 5110, "a"),
                    ("contact", -1535, 4940, -1365, 5110, "a"),
                    ("contact", -1195, 4940, -1025, 5110, "a"),
                    ("contact", -855, 4940, -685, 5110, "a"),
                    ("contact", -515, 4940, -345, 5110, "a"),
                    ("li", -2295, 4820, -265, 5230, "a"),
                    ("mcon", -2085, 4940, -1915, 5110, "a"),
                    ("mcon", -1725, 4940, -1555, 5110, "a"),
                    ("mcon", -1365, 4940, -1195, 5110, "a"),
                    ("mcon", -1005, 4940, -835, 5110, "a"),
                    ("mcon", -645, 4940, -475, 5110, "a"),
                    ("m1", -2145, 4895, -415, 5155, "a"),
                    ("poly", 140, 4890, 2420, 5160, "b"),
                    ("contact", 345, 4940, 515, 5110, "b"),
                    ("contact", 685, 4940, 855, 5110, "b"),
                    ("contact", 1025, 4940, 1195, 5110, "b"),
                    ("contact", 1365, 4940, 1535, 5110, "b"),
                    ("contact", 1705, 4940, 1875, 5110, "b"),
                    ("contact", 2045, 4940, 2215, 5110, "b"),
                    ("li", 265, 4820, 2295, 5230, "b"),
                    ("mcon", 475, 4940, 645, 5110, "b"),
                    ("mcon", 835, 4940, 1005, 5110, "b"),
                    ("mcon", 1195, 4940, 1365, 5110, "b"),
                    ("mcon", 1555, 4940, 1725, 5110, "b"),
                    ("mcon", 1915, 4940, 2085, 5110, "b"),
                    ("m1", 415, 4895, 2145, 5155, "b"),
                    ("npc", -2315, 4840, 2315, 5210, ""),
                    ("nplus", -2810, -125, 2810, 2600, ""),
                    ("pplus", -2810, 2600, 2810, 3510, ""),
                    ("nplus", -2810, 3510, 2810, 4770, ""),
                ],
                dummies: &[],
                instances: &[],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("X3", (30000, 20000, 180, false), 1)],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[("m1", 0, 0, 100, 100, "")],
                dummies: &[],
                instances: &[],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f38613366646264346531663310011a070a0170100318011a070a0171100318011a070a0178100318011a090a037673731003180322790a01700a01710a037673730a0178122c0a02583112126f757465725f6233393734373636636133651a060a016e1201701a0a0a037673731203767373123b0a0258431211706169725f3533643533333837656363351a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1), ("X1", 2)],
            },
            BlockCase {
                module: "0a11706169725f35336435333338376563633510011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322fb010a01610a01620a037673730a01781a410a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d32523b0a01621201621a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d33523b0a01781201781a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140d00f48e8075001580122220a200a024d310a024d321a120102030405060708090a0b0c0d0e0f10111222020102",
                blocks: &[],
            },
            BlockCase {
                module: "0a126f757465725f62333937343736366361336510011a070a016e100318011a090a0376737310031803224e0a016e0a036f776e0a03767373123f0a0258331211706169725f3533643533333837656363351a060a016112016e1a080a016212036f776e1a0a0a0376737312037673731a080a017812036f776e",
                blocks: &[("X3", 1)],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &[],
        recorded: &[],
        groups: &[
            Expected::Found {
                group: "X1/X3/M1+M2",
                members: &["X1/X3/M1", "X1/X3/M2"],
                unrelated: true,
                equal: true,
                held: &[
                    (
                        "X1/X3/M1",
                        &["p", "vss"],
                        "X1",
                        "",
                        &[
                            Rect {
                                x0: 30140,
                                y0: 55355,
                                x1: 31140,
                                y1: 56355,
                            },
                            Rect {
                                x0: 31420,
                                y0: 55355,
                                x1: 32420,
                                y1: 56355,
                            },
                        ],
                    ),
                    (
                        "X1/X3/M2",
                        &["X1/own", "vss"],
                        "X1",
                        "",
                        &[
                            Rect {
                                x0: 27580,
                                y0: 55355,
                                x1: 28580,
                                y1: 56355,
                            },
                            Rect {
                                x0: 28860,
                                y0: 55355,
                                x1: 29860,
                                y1: 56355,
                            },
                        ],
                    ),
                ],
            },
            Expected::Found {
                group: "XC/M1+M2",
                members: &["XC/M1", "XC/M2"],
                unrelated: true,
                equal: true,
                held: &[
                    (
                        "XC/M1",
                        &["p", "vss"],
                        "XC",
                        "",
                        &[
                            Rect {
                                x0: 2580,
                                y0: -7645,
                                x1: 3580,
                                y1: -6645,
                            },
                            Rect {
                                x0: 3860,
                                y0: -7645,
                                x1: 4860,
                                y1: -6645,
                            },
                        ],
                    ),
                    (
                        "XC/M2",
                        &["q", "vss"],
                        "XC",
                        "",
                        &[
                            Rect {
                                x0: 5140,
                                y0: -7645,
                                x1: 6140,
                                y1: -6645,
                            },
                            Rect {
                                x0: 6420,
                                y0: -7645,
                                x1: 7420,
                                y1: -6645,
                            },
                        ],
                    ),
                ],
            },
        ],
        fingers: &[("XC/M1", 2), ("XC/M2", 2), ("X1/X3/M1", 2), ("X1/X3/M2", 2)],
    },
    Case {
        name: "external",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("XC", (0, 0, 0, false), 1)],
            },
            CellCase {
                subcell: false,
                external: true,
                shapes: &[("m1", 0, 0, 100, 100, "p")],
                dummies: &[],
                instances: &[],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f38613366646264346531663310011a070a0170100318011a070a0171100318011a070a0178100318011a090a037673731003180322790a01700a01710a037673730a0178122c0a02583112126f757465725f6233393734373636636133651a060a016e1201701a0a0a037673731203767373123b0a0258431211706169725f3533643533333837656363351a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1), ("X1", 2)],
            },
            BlockCase {
                module: "0a11706169725f35336435333338376563633510011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322fb010a01610a01620a037673730a01781a410a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d32523b0a01621201621a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d33523b0a01781201781a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140d00f48e8075001580122220a200a024d310a024d321a120102030405060708090a0b0c0d0e0f10111222020102",
                blocks: &[],
            },
            BlockCase {
                module: "0a126f757465725f62333937343736366361336510011a070a016e100318011a090a0376737310031803224e0a016e0a036f776e0a03767373123f0a0258331211706169725f3533643533333837656363351a060a016112016e1a080a016212036f776e1a0a0a0376737312037673731a080a017812036f776e",
                blocks: &[("X3", 1)],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &[],
        recorded: &[],
        groups: &[],
        fingers: &[],
    },
    Case {
        name: "neither_property",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("XC", (0, 0, 0, false), 1)],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[
                    ("contact", -725, 65, -555, 235, "vss"),
                    ("contact", -725, 405, -555, 575, "vss"),
                    ("contact", -725, 745, -555, 915, "vss"),
                    ("contact", -725, 1085, -555, 1255, "vss"),
                    ("contact", -725, 1425, -555, 1595, "vss"),
                    ("contact", -725, 1765, -555, 1935, "vss"),
                    ("li", -725, -15, -555, 2015, "vss"),
                    ("mcon", -725, 15, -555, 185, "vss"),
                    ("mcon", -725, 375, -555, 545, "vss"),
                    ("mcon", -725, 735, -555, 905, "vss"),
                    ("mcon", -725, 1095, -555, 1265, "vss"),
                    ("mcon", -725, 1455, -555, 1625, "vss"),
                    ("mcon", -725, 1815, -555, 1985, "vss"),
                    ("m1", -770, -45, -510, 2045, "vss"),
                    ("poly", -500, -455, 500, 2130, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 555, 65, 725, 235, "x"),
                    ("contact", 555, 405, 725, 575, "x"),
                    ("contact", 555, 745, 725, 915, "x"),
                    ("contact", 555, 1085, 725, 1255, "x"),
                    ("contact", 555, 1425, 725, 1595, "x"),
                    ("contact", 555, 1765, 725, 1935, "x"),
                    ("li", 555, -15, 725, 2015, "x"),
                    ("mcon", 555, 15, 725, 185, "x"),
                    ("mcon", 555, 375, 725, 545, "x"),
                    ("mcon", 555, 735, 725, 905, "x"),
                    ("mcon", 555, 1095, 725, 1265, "x"),
                    ("mcon", 555, 1455, 725, 1625, "x"),
                    ("mcon", 555, 1815, 725, 1985, "x"),
                    ("m1", 510, -45, 770, 2045, "x"),
                    ("diff", -765, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 765, 2000, "x"),
                    ("poly", -500, -455, 500, -185, "x"),
                    ("contact", -255, -405, -85, -235, "x"),
                    ("contact", 85, -405, 255, -235, "x"),
                    ("li", -335, -405, 335, -235, "x"),
                    ("mcon", -265, -405, -95, -235, "x"),
                    ("mcon", 95, -405, 265, -235, "x"),
                    ("m1", -325, -450, 325, -190, "x"),
                    ("npc", -355, -505, 355, -135, ""),
                    ("tap", -2685, 3205, 2685, 3375, "vss"),
                    ("contact", -2465, 3205, -2295, 3375, "vss"),
                    ("contact", -2125, 3205, -1955, 3375, "vss"),
                    ("contact", -1785, 3205, -1615, 3375, "vss"),
                    ("contact", -1445, 3205, -1275, 3375, "vss"),
                    ("contact", -1105, 3205, -935, 3375, "vss"),
                    ("contact", -765, 3205, -595, 3375, "vss"),
                    ("contact", -425, 3205, -255, 3375, "vss"),
                    ("contact", -85, 3205, 85, 3375, "vss"),
                    ("contact", 255, 3205, 425, 3375, "vss"),
                    ("contact", 595, 3205, 765, 3375, "vss"),
                    ("contact", 935, 3205, 1105, 3375, "vss"),
                    ("contact", 1275, 3205, 1445, 3375, "vss"),
                    ("contact", 1615, 3205, 1785, 3375, "vss"),
                    ("contact", 1955, 3205, 2125, 3375, "vss"),
                    ("contact", 2295, 3205, 2465, 3375, "vss"),
                    ("li", -2685, 3205, 2685, 3375, "vss"),
                    ("mcon", -2605, 3205, -2435, 3375, "vss"),
                    ("mcon", -2245, 3205, -2075, 3375, "vss"),
                    ("mcon", -1885, 3205, -1715, 3375, "vss"),
                    ("mcon", -1525, 3205, -1355, 3375, "vss"),
                    ("mcon", -1165, 3205, -995, 3375, "vss"),
                    ("mcon", -805, 3205, -635, 3375, "vss"),
                    ("mcon", -445, 3205, -275, 3375, "vss"),
                    ("mcon", -85, 3205, 85, 3375, "vss"),
                    ("mcon", 275, 3205, 445, 3375, "vss"),
                    ("mcon", 635, 3205, 805, 3375, "vss"),
                    ("mcon", 995, 3205, 1165, 3375, "vss"),
                    ("mcon", 1355, 3205, 1525, 3375, "vss"),
                    ("mcon", 1715, 3205, 1885, 3375, "vss"),
                    ("mcon", 2075, 3205, 2245, 3375, "vss"),
                    ("mcon", 2435, 3205, 2605, 3375, "vss"),
                    ("m1", -2685, 3130, 2685, 3450, "vss"),
                    ("contact", -2645, 4400, -2475, 4570, "vss"),
                    ("contact", -2645, 4060, -2475, 4230, "vss"),
                    ("contact", -2645, 3720, -2475, 3890, "vss"),
                    ("li", -2765, 3640, -2355, 4650, "vss"),
                    ("mcon", -2645, 4240, -2475, 4410, "vss"),
                    ("mcon", -2645, 3880, -2475, 4050, "vss"),
                    ("m1", -2690, 3820, -2430, 4470, "vss"),
                    ("poly", -2420, 3515, -1420, 5160, "a"),
                    ("diff", -2420, 3645, -1420, 4645, ""),
                    ("contact", -1365, 4400, -1195, 4570, "a"),
                    ("contact", -1365, 4060, -1195, 4230, "a"),
                    ("contact", -1365, 3720, -1195, 3890, "a"),
                    ("li", -1485, 3640, -1075, 4650, "a"),
                    ("mcon", -1365, 4240, -1195, 4410, "a"),
                    ("mcon", -1365, 3880, -1195, 4050, "a"),
                    ("m1", -1410, 3820, -1150, 4470, "a"),
                    ("poly", -1140, 3515, -140, 5160, "a"),
                    ("diff", -1140, 3645, -140, 4645, ""),
                    ("contact", -85, 4400, 85, 4570, "vss"),
                    ("contact", -85, 4060, 85, 4230, "vss"),
                    ("contact", -85, 3720, 85, 3890, "vss"),
                    ("li", -205, 3640, 205, 4650, "vss"),
                    ("mcon", -85, 4240, 85, 4410, "vss"),
                    ("mcon", -85, 3880, 85, 4050, "vss"),
                    ("m1", -130, 3820, 130, 4470, "vss"),
                    ("poly", 140, 3515, 1140, 5160, "b"),
                    ("diff", 140, 3645, 1140, 4645, ""),
                    ("contact", 1195, 4400, 1365, 4570, "b"),
                    ("contact", 1195, 4060, 1365, 4230, "b"),
                    ("contact", 1195, 3720, 1365, 3890, "b"),
                    ("li", 1075, 3640, 1485, 4650, "b"),
                    ("mcon", 1195, 4240, 1365, 4410, "b"),
                    ("mcon", 1195, 3880, 1365, 4050, "b"),
                    ("m1", 1150, 3820, 1410, 4470, "b"),
                    ("poly", 1420, 3515, 2420, 5160, "b"),
                    ("diff", 1420, 3645, 2420, 4645, ""),
                    ("contact", 2475, 4400, 2645, 4570, "vss"),
                    ("contact", 2475, 4060, 2645, 4230, "vss"),
                    ("contact", 2475, 3720, 2645, 3890, "vss"),
                    ("li", 2355, 3640, 2765, 4650, "vss"),
                    ("mcon", 2475, 4240, 2645, 4410, "vss"),
                    ("mcon", 2475, 3880, 2645, 4050, "vss"),
                    ("m1", 2430, 3820, 2690, 4470, "vss"),
                    ("diff", -2685, 3645, -2420, 4645, "vss"),
                    ("diff", -1420, 3645, -1140, 4645, "a"),
                    ("diff", -140, 3645, 140, 4645, "vss"),
                    ("diff", 1140, 3645, 1420, 4645, "b"),
                    ("diff", 2420, 3645, 2685, 4645, "vss"),
                    ("poly", -2420, 4890, -140, 5160, "a"),
                    ("contact", -2215, 4940, -2045, 5110, "a"),
                    ("contact", -1875, 4940, -1705, 5110, "a"),
                    ("contact", -1535, 4940, -1365, 5110, "a"),
                    ("contact", -1195, 4940, -1025, 5110, "a"),
                    ("contact", -855, 4940, -685, 5110, "a"),
                    ("contact", -515, 4940, -345, 5110, "a"),
                    ("li", -2295, 4820, -265, 5230, "a"),
                    ("mcon", -2085, 4940, -1915, 5110, "a"),
                    ("mcon", -1725, 4940, -1555, 5110, "a"),
                    ("mcon", -1365, 4940, -1195, 5110, "a"),
                    ("mcon", -1005, 4940, -835, 5110, "a"),
                    ("mcon", -645, 4940, -475, 5110, "a"),
                    ("m1", -2145, 4895, -415, 5155, "a"),
                    ("poly", 140, 4890, 2420, 5160, "b"),
                    ("contact", 345, 4940, 515, 5110, "b"),
                    ("contact", 685, 4940, 855, 5110, "b"),
                    ("contact", 1025, 4940, 1195, 5110, "b"),
                    ("contact", 1365, 4940, 1535, 5110, "b"),
                    ("contact", 1705, 4940, 1875, 5110, "b"),
                    ("contact", 2045, 4940, 2215, 5110, "b"),
                    ("li", 265, 4820, 2295, 5230, "b"),
                    ("mcon", 475, 4940, 645, 5110, "b"),
                    ("mcon", 835, 4940, 1005, 5110, "b"),
                    ("mcon", 1195, 4940, 1365, 5110, "b"),
                    ("mcon", 1555, 4940, 1725, 5110, "b"),
                    ("mcon", 1915, 4940, 2085, 5110, "b"),
                    ("m1", 415, 4895, 2145, 5155, "b"),
                    ("npc", -2315, 4840, 2315, 5210, ""),
                    ("nplus", -2810, -125, 2810, 2600, ""),
                    ("pplus", -2810, 2600, 2810, 3510, ""),
                    ("nplus", -2810, 3510, 2810, 4770, ""),
                ],
                dummies: &[],
                instances: &[],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f38333534633637663231386610011a070a0170100318011a070a0171100318011a070a0178100318011a090a0376737310031803224c0a01700a01710a037673730a0178123c0a02584312126c6f6f73655f3963666365333730363433361a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1)],
            },
            BlockCase {
                module: "0a126c6f6f73655f39636663653337303634333610011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322ea010a01610a01620a037673730a01781a410a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d32523b0a01621201621a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d33523b0a01781201781a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140d00f48e8075001580122110a0f0a024d310a024d321a050102031012",
                blocks: &[],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &[],
        recorded: &[],
        groups: &[],
        fingers: &[],
    },
    Case {
        name: "recorded",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[
                    ("XC", (5000, -3000, 0, true), 1),
                    ("X1", (0, 40000, 0, false), 2),
                ],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[
                    ("contact", -725, 65, -555, 235, "vss"),
                    ("contact", -725, 405, -555, 575, "vss"),
                    ("contact", -725, 745, -555, 915, "vss"),
                    ("contact", -725, 1085, -555, 1255, "vss"),
                    ("contact", -725, 1425, -555, 1595, "vss"),
                    ("contact", -725, 1765, -555, 1935, "vss"),
                    ("li", -725, -15, -555, 2015, "vss"),
                    ("mcon", -725, 15, -555, 185, "vss"),
                    ("mcon", -725, 375, -555, 545, "vss"),
                    ("mcon", -725, 735, -555, 905, "vss"),
                    ("mcon", -725, 1095, -555, 1265, "vss"),
                    ("mcon", -725, 1455, -555, 1625, "vss"),
                    ("mcon", -725, 1815, -555, 1985, "vss"),
                    ("m1", -770, -45, -510, 2045, "vss"),
                    ("poly", -500, -455, 500, 2130, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 555, 65, 725, 235, "x"),
                    ("contact", 555, 405, 725, 575, "x"),
                    ("contact", 555, 745, 725, 915, "x"),
                    ("contact", 555, 1085, 725, 1255, "x"),
                    ("contact", 555, 1425, 725, 1595, "x"),
                    ("contact", 555, 1765, 725, 1935, "x"),
                    ("li", 555, -15, 725, 2015, "x"),
                    ("mcon", 555, 15, 725, 185, "x"),
                    ("mcon", 555, 375, 725, 545, "x"),
                    ("mcon", 555, 735, 725, 905, "x"),
                    ("mcon", 555, 1095, 725, 1265, "x"),
                    ("mcon", 555, 1455, 725, 1625, "x"),
                    ("mcon", 555, 1815, 725, 1985, "x"),
                    ("m1", 510, -45, 770, 2045, "x"),
                    ("diff", -765, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 765, 2000, "x"),
                    ("poly", -500, -455, 500, -185, "x"),
                    ("contact", -255, -405, -85, -235, "x"),
                    ("contact", 85, -405, 255, -235, "x"),
                    ("li", -335, -405, 335, -235, "x"),
                    ("mcon", -265, -405, -95, -235, "x"),
                    ("mcon", 95, -405, 265, -235, "x"),
                    ("m1", -325, -450, 325, -190, "x"),
                    ("npc", -355, -505, 355, -135, ""),
                    ("tap", -2685, 3205, 2685, 3375, "vss"),
                    ("contact", -2465, 3205, -2295, 3375, "vss"),
                    ("contact", -2125, 3205, -1955, 3375, "vss"),
                    ("contact", -1785, 3205, -1615, 3375, "vss"),
                    ("contact", -1445, 3205, -1275, 3375, "vss"),
                    ("contact", -1105, 3205, -935, 3375, "vss"),
                    ("contact", -765, 3205, -595, 3375, "vss"),
                    ("contact", -425, 3205, -255, 3375, "vss"),
                    ("contact", -85, 3205, 85, 3375, "vss"),
                    ("contact", 255, 3205, 425, 3375, "vss"),
                    ("contact", 595, 3205, 765, 3375, "vss"),
                    ("contact", 935, 3205, 1105, 3375, "vss"),
                    ("contact", 1275, 3205, 1445, 3375, "vss"),
                    ("contact", 1615, 3205, 1785, 3375, "vss"),
                    ("contact", 1955, 3205, 2125, 3375, "vss"),
                    ("contact", 2295, 3205, 2465, 3375, "vss"),
                    ("li", -2685, 3205, 2685, 3375, "vss"),
                    ("mcon", -2605, 3205, -2435, 3375, "vss"),
                    ("mcon", -2245, 3205, -2075, 3375, "vss"),
                    ("mcon", -1885, 3205, -1715, 3375, "vss"),
                    ("mcon", -1525, 3205, -1355, 3375, "vss"),
                    ("mcon", -1165, 3205, -995, 3375, "vss"),
                    ("mcon", -805, 3205, -635, 3375, "vss"),
                    ("mcon", -445, 3205, -275, 3375, "vss"),
                    ("mcon", -85, 3205, 85, 3375, "vss"),
                    ("mcon", 275, 3205, 445, 3375, "vss"),
                    ("mcon", 635, 3205, 805, 3375, "vss"),
                    ("mcon", 995, 3205, 1165, 3375, "vss"),
                    ("mcon", 1355, 3205, 1525, 3375, "vss"),
                    ("mcon", 1715, 3205, 1885, 3375, "vss"),
                    ("mcon", 2075, 3205, 2245, 3375, "vss"),
                    ("mcon", 2435, 3205, 2605, 3375, "vss"),
                    ("m1", -2685, 3130, 2685, 3450, "vss"),
                    ("contact", -2645, 4400, -2475, 4570, "vss"),
                    ("contact", -2645, 4060, -2475, 4230, "vss"),
                    ("contact", -2645, 3720, -2475, 3890, "vss"),
                    ("li", -2765, 3640, -2355, 4650, "vss"),
                    ("mcon", -2645, 4240, -2475, 4410, "vss"),
                    ("mcon", -2645, 3880, -2475, 4050, "vss"),
                    ("m1", -2690, 3820, -2430, 4470, "vss"),
                    ("poly", -2420, 3515, -1420, 5160, "a"),
                    ("diff", -2420, 3645, -1420, 4645, ""),
                    ("contact", -1365, 4400, -1195, 4570, "a"),
                    ("contact", -1365, 4060, -1195, 4230, "a"),
                    ("contact", -1365, 3720, -1195, 3890, "a"),
                    ("li", -1485, 3640, -1075, 4650, "a"),
                    ("mcon", -1365, 4240, -1195, 4410, "a"),
                    ("mcon", -1365, 3880, -1195, 4050, "a"),
                    ("m1", -1410, 3820, -1150, 4470, "a"),
                    ("poly", -1140, 3515, -140, 5160, "a"),
                    ("diff", -1140, 3645, -140, 4645, ""),
                    ("contact", -85, 4400, 85, 4570, "vss"),
                    ("contact", -85, 4060, 85, 4230, "vss"),
                    ("contact", -85, 3720, 85, 3890, "vss"),
                    ("li", -205, 3640, 205, 4650, "vss"),
                    ("mcon", -85, 4240, 85, 4410, "vss"),
                    ("mcon", -85, 3880, 85, 4050, "vss"),
                    ("m1", -130, 3820, 130, 4470, "vss"),
                    ("poly", 140, 3515, 1140, 5160, "b"),
                    ("diff", 140, 3645, 1140, 4645, ""),
                    ("contact", 1195, 4400, 1365, 4570, "b"),
                    ("contact", 1195, 4060, 1365, 4230, "b"),
                    ("contact", 1195, 3720, 1365, 3890, "b"),
                    ("li", 1075, 3640, 1485, 4650, "b"),
                    ("mcon", 1195, 4240, 1365, 4410, "b"),
                    ("mcon", 1195, 3880, 1365, 4050, "b"),
                    ("m1", 1150, 3820, 1410, 4470, "b"),
                    ("poly", 1420, 3515, 2420, 5160, "b"),
                    ("diff", 1420, 3645, 2420, 4645, ""),
                    ("contact", 2475, 4400, 2645, 4570, "vss"),
                    ("contact", 2475, 4060, 2645, 4230, "vss"),
                    ("contact", 2475, 3720, 2645, 3890, "vss"),
                    ("li", 2355, 3640, 2765, 4650, "vss"),
                    ("mcon", 2475, 4240, 2645, 4410, "vss"),
                    ("mcon", 2475, 3880, 2645, 4050, "vss"),
                    ("m1", 2430, 3820, 2690, 4470, "vss"),
                    ("diff", -2685, 3645, -2420, 4645, "vss"),
                    ("diff", -1420, 3645, -1140, 4645, "a"),
                    ("diff", -140, 3645, 140, 4645, "vss"),
                    ("diff", 1140, 3645, 1420, 4645, "b"),
                    ("diff", 2420, 3645, 2685, 4645, "vss"),
                    ("poly", -2420, 4890, -140, 5160, "a"),
                    ("contact", -2215, 4940, -2045, 5110, "a"),
                    ("contact", -1875, 4940, -1705, 5110, "a"),
                    ("contact", -1535, 4940, -1365, 5110, "a"),
                    ("contact", -1195, 4940, -1025, 5110, "a"),
                    ("contact", -855, 4940, -685, 5110, "a"),
                    ("contact", -515, 4940, -345, 5110, "a"),
                    ("li", -2295, 4820, -265, 5230, "a"),
                    ("mcon", -2085, 4940, -1915, 5110, "a"),
                    ("mcon", -1725, 4940, -1555, 5110, "a"),
                    ("mcon", -1365, 4940, -1195, 5110, "a"),
                    ("mcon", -1005, 4940, -835, 5110, "a"),
                    ("mcon", -645, 4940, -475, 5110, "a"),
                    ("m1", -2145, 4895, -415, 5155, "a"),
                    ("poly", 140, 4890, 2420, 5160, "b"),
                    ("contact", 345, 4940, 515, 5110, "b"),
                    ("contact", 685, 4940, 855, 5110, "b"),
                    ("contact", 1025, 4940, 1195, 5110, "b"),
                    ("contact", 1365, 4940, 1535, 5110, "b"),
                    ("contact", 1705, 4940, 1875, 5110, "b"),
                    ("contact", 2045, 4940, 2215, 5110, "b"),
                    ("li", 265, 4820, 2295, 5230, "b"),
                    ("mcon", 475, 4940, 645, 5110, "b"),
                    ("mcon", 835, 4940, 1005, 5110, "b"),
                    ("mcon", 1195, 4940, 1365, 5110, "b"),
                    ("mcon", 1555, 4940, 1725, 5110, "b"),
                    ("mcon", 1915, 4940, 2085, 5110, "b"),
                    ("m1", 415, 4895, 2145, 5155, "b"),
                    ("npc", -2315, 4840, 2315, 5210, ""),
                    ("nplus", -2810, -125, 2810, 2600, ""),
                    ("pplus", -2810, 2600, 2810, 3510, ""),
                    ("nplus", -2810, 3510, 2810, 4770, ""),
                ],
                dummies: &[],
                instances: &[],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("X3", (30000, 20000, 180, false), 1)],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f38613366646264346531663310011a070a0170100318011a070a0171100318011a070a0178100318011a090a037673731003180322790a01700a01710a037673730a0178122c0a02583112126f757465725f6233393734373636636133651a060a016e1201701a0a0a037673731203767373123b0a0258431211706169725f3533643533333837656363351a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1), ("X1", 2)],
            },
            BlockCase {
                module: "0a11706169725f35336435333338376563633510011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322fb010a01610a01620a037673730a01781a410a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d32523b0a01621201621a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d33523b0a01781201781a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140d00f48e8075001580122220a200a024d310a024d321a120102030405060708090a0b0c0d0e0f10111222020102",
                blocks: &[],
            },
            BlockCase {
                module: "0a126f757465725f62333937343736366361336510011a070a016e100318011a090a0376737310031803224e0a016e0a036f776e0a03767373123f0a0258331211706169725f3533643533333837656363351a060a016112016e1a080a016212036f776e1a0a0a0376737312037673731a080a017812036f776e",
                blocks: &[("X3", 1)],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &["XC"],
        recorded: &[("XC/M1+M2", &[("XC/M1", 1), ("XC/M2", 1)])],
        groups: &[
            Expected::Found {
                group: "X1/X3/M1+M2",
                members: &["X1/X3/M1", "X1/X3/M2"],
                unrelated: true,
                equal: true,
                held: &[
                    (
                        "X1/X3/M1",
                        &["p", "vss"],
                        "X1",
                        "",
                        &[
                            Rect {
                                x0: 30140,
                                y0: 55355,
                                x1: 31140,
                                y1: 56355,
                            },
                            Rect {
                                x0: 31420,
                                y0: 55355,
                                x1: 32420,
                                y1: 56355,
                            },
                        ],
                    ),
                    (
                        "X1/X3/M2",
                        &["X1/own", "vss"],
                        "X1",
                        "",
                        &[
                            Rect {
                                x0: 27580,
                                y0: 55355,
                                x1: 28580,
                                y1: 56355,
                            },
                            Rect {
                                x0: 28860,
                                y0: 55355,
                                x1: 29860,
                                y1: 56355,
                            },
                        ],
                    ),
                ],
            },
            Expected::Recorded(0),
        ],
        fingers: &[("XC/M1", 1), ("XC/M2", 1), ("X1/X3/M1", 2), ("X1/X3/M2", 2)],
    },
    Case {
        name: "subcell_passed",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("XC", (0, 0, 0, false), 1), ("X1", (0, 40000, 0, false), 2)],
            },
            CellCase {
                subcell: true,
                external: false,
                shapes: &[
                    ("contact", -725, 65, -555, 235, "vss"),
                    ("contact", -725, 405, -555, 575, "vss"),
                    ("contact", -725, 745, -555, 915, "vss"),
                    ("contact", -725, 1085, -555, 1255, "vss"),
                    ("contact", -725, 1425, -555, 1595, "vss"),
                    ("contact", -725, 1765, -555, 1935, "vss"),
                    ("li", -725, -15, -555, 2015, "vss"),
                    ("mcon", -725, 15, -555, 185, "vss"),
                    ("mcon", -725, 375, -555, 545, "vss"),
                    ("mcon", -725, 735, -555, 905, "vss"),
                    ("mcon", -725, 1095, -555, 1265, "vss"),
                    ("mcon", -725, 1455, -555, 1625, "vss"),
                    ("mcon", -725, 1815, -555, 1985, "vss"),
                    ("m1", -770, -45, -510, 2045, "vss"),
                    ("poly", -500, -455, 500, 2130, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 555, 65, 725, 235, "x"),
                    ("contact", 555, 405, 725, 575, "x"),
                    ("contact", 555, 745, 725, 915, "x"),
                    ("contact", 555, 1085, 725, 1255, "x"),
                    ("contact", 555, 1425, 725, 1595, "x"),
                    ("contact", 555, 1765, 725, 1935, "x"),
                    ("li", 555, -15, 725, 2015, "x"),
                    ("mcon", 555, 15, 725, 185, "x"),
                    ("mcon", 555, 375, 725, 545, "x"),
                    ("mcon", 555, 735, 725, 905, "x"),
                    ("mcon", 555, 1095, 725, 1265, "x"),
                    ("mcon", 555, 1455, 725, 1625, "x"),
                    ("mcon", 555, 1815, 725, 1985, "x"),
                    ("m1", 510, -45, 770, 2045, "x"),
                    ("diff", -765, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 765, 2000, "x"),
                    ("poly", -500, -455, 500, -185, "x"),
                    ("contact", -255, -405, -85, -235, "x"),
                    ("contact", 85, -405, 255, -235, "x"),
                    ("li", -335, -405, 335, -235, "x"),
                    ("mcon", -265, -405, -95, -235, "x"),
                    ("mcon", 95, -405, 265, -235, "x"),
                    ("m1", -325, -450, 325, -190, "x"),
                    ("npc", -355, -505, 355, -135, ""),
                    ("tap", -2685, 3205, 2685, 3375, "vss"),
                    ("contact", -2465, 3205, -2295, 3375, "vss"),
                    ("contact", -2125, 3205, -1955, 3375, "vss"),
                    ("contact", -1785, 3205, -1615, 3375, "vss"),
                    ("contact", -1445, 3205, -1275, 3375, "vss"),
                    ("contact", -1105, 3205, -935, 3375, "vss"),
                    ("contact", -765, 3205, -595, 3375, "vss"),
                    ("contact", -425, 3205, -255, 3375, "vss"),
                    ("contact", -85, 3205, 85, 3375, "vss"),
                    ("contact", 255, 3205, 425, 3375, "vss"),
                    ("contact", 595, 3205, 765, 3375, "vss"),
                    ("contact", 935, 3205, 1105, 3375, "vss"),
                    ("contact", 1275, 3205, 1445, 3375, "vss"),
                    ("contact", 1615, 3205, 1785, 3375, "vss"),
                    ("contact", 1955, 3205, 2125, 3375, "vss"),
                    ("contact", 2295, 3205, 2465, 3375, "vss"),
                    ("li", -2685, 3205, 2685, 3375, "vss"),
                    ("mcon", -2605, 3205, -2435, 3375, "vss"),
                    ("mcon", -2245, 3205, -2075, 3375, "vss"),
                    ("mcon", -1885, 3205, -1715, 3375, "vss"),
                    ("mcon", -1525, 3205, -1355, 3375, "vss"),
                    ("mcon", -1165, 3205, -995, 3375, "vss"),
                    ("mcon", -805, 3205, -635, 3375, "vss"),
                    ("mcon", -445, 3205, -275, 3375, "vss"),
                    ("mcon", -85, 3205, 85, 3375, "vss"),
                    ("mcon", 275, 3205, 445, 3375, "vss"),
                    ("mcon", 635, 3205, 805, 3375, "vss"),
                    ("mcon", 995, 3205, 1165, 3375, "vss"),
                    ("mcon", 1355, 3205, 1525, 3375, "vss"),
                    ("mcon", 1715, 3205, 1885, 3375, "vss"),
                    ("mcon", 2075, 3205, 2245, 3375, "vss"),
                    ("mcon", 2435, 3205, 2605, 3375, "vss"),
                    ("m1", -2685, 3130, 2685, 3450, "vss"),
                    ("contact", -2645, 4400, -2475, 4570, "vss"),
                    ("contact", -2645, 4060, -2475, 4230, "vss"),
                    ("contact", -2645, 3720, -2475, 3890, "vss"),
                    ("li", -2765, 3640, -2355, 4650, "vss"),
                    ("mcon", -2645, 4240, -2475, 4410, "vss"),
                    ("mcon", -2645, 3880, -2475, 4050, "vss"),
                    ("m1", -2690, 3820, -2430, 4470, "vss"),
                    ("poly", -2420, 3515, -1420, 5160, "a"),
                    ("diff", -2420, 3645, -1420, 4645, ""),
                    ("contact", -1365, 4400, -1195, 4570, "a"),
                    ("contact", -1365, 4060, -1195, 4230, "a"),
                    ("contact", -1365, 3720, -1195, 3890, "a"),
                    ("li", -1485, 3640, -1075, 4650, "a"),
                    ("mcon", -1365, 4240, -1195, 4410, "a"),
                    ("mcon", -1365, 3880, -1195, 4050, "a"),
                    ("m1", -1410, 3820, -1150, 4470, "a"),
                    ("poly", -1140, 3515, -140, 5160, "a"),
                    ("diff", -1140, 3645, -140, 4645, ""),
                    ("contact", -85, 4400, 85, 4570, "vss"),
                    ("contact", -85, 4060, 85, 4230, "vss"),
                    ("contact", -85, 3720, 85, 3890, "vss"),
                    ("li", -205, 3640, 205, 4650, "vss"),
                    ("mcon", -85, 4240, 85, 4410, "vss"),
                    ("mcon", -85, 3880, 85, 4050, "vss"),
                    ("m1", -130, 3820, 130, 4470, "vss"),
                    ("poly", 140, 3515, 1140, 5160, "b"),
                    ("diff", 140, 3645, 1140, 4645, ""),
                    ("contact", 1195, 4400, 1365, 4570, "b"),
                    ("contact", 1195, 4060, 1365, 4230, "b"),
                    ("contact", 1195, 3720, 1365, 3890, "b"),
                    ("li", 1075, 3640, 1485, 4650, "b"),
                    ("mcon", 1195, 4240, 1365, 4410, "b"),
                    ("mcon", 1195, 3880, 1365, 4050, "b"),
                    ("m1", 1150, 3820, 1410, 4470, "b"),
                    ("poly", 1420, 3515, 2420, 5160, "b"),
                    ("diff", 1420, 3645, 2420, 4645, ""),
                    ("contact", 2475, 4400, 2645, 4570, "vss"),
                    ("contact", 2475, 4060, 2645, 4230, "vss"),
                    ("contact", 2475, 3720, 2645, 3890, "vss"),
                    ("li", 2355, 3640, 2765, 4650, "vss"),
                    ("mcon", 2475, 4240, 2645, 4410, "vss"),
                    ("mcon", 2475, 3880, 2645, 4050, "vss"),
                    ("m1", 2430, 3820, 2690, 4470, "vss"),
                    ("diff", -2685, 3645, -2420, 4645, "vss"),
                    ("diff", -1420, 3645, -1140, 4645, "a"),
                    ("diff", -140, 3645, 140, 4645, "vss"),
                    ("diff", 1140, 3645, 1420, 4645, "b"),
                    ("diff", 2420, 3645, 2685, 4645, "vss"),
                    ("poly", -2420, 4890, -140, 5160, "a"),
                    ("contact", -2215, 4940, -2045, 5110, "a"),
                    ("contact", -1875, 4940, -1705, 5110, "a"),
                    ("contact", -1535, 4940, -1365, 5110, "a"),
                    ("contact", -1195, 4940, -1025, 5110, "a"),
                    ("contact", -855, 4940, -685, 5110, "a"),
                    ("contact", -515, 4940, -345, 5110, "a"),
                    ("li", -2295, 4820, -265, 5230, "a"),
                    ("mcon", -2085, 4940, -1915, 5110, "a"),
                    ("mcon", -1725, 4940, -1555, 5110, "a"),
                    ("mcon", -1365, 4940, -1195, 5110, "a"),
                    ("mcon", -1005, 4940, -835, 5110, "a"),
                    ("mcon", -645, 4940, -475, 5110, "a"),
                    ("m1", -2145, 4895, -415, 5155, "a"),
                    ("poly", 140, 4890, 2420, 5160, "b"),
                    ("contact", 345, 4940, 515, 5110, "b"),
                    ("contact", 685, 4940, 855, 5110, "b"),
                    ("contact", 1025, 4940, 1195, 5110, "b"),
                    ("contact", 1365, 4940, 1535, 5110, "b"),
                    ("contact", 1705, 4940, 1875, 5110, "b"),
                    ("contact", 2045, 4940, 2215, 5110, "b"),
                    ("li", 265, 4820, 2295, 5230, "b"),
                    ("mcon", 475, 4940, 645, 5110, "b"),
                    ("mcon", 835, 4940, 1005, 5110, "b"),
                    ("mcon", 1195, 4940, 1365, 5110, "b"),
                    ("mcon", 1555, 4940, 1725, 5110, "b"),
                    ("mcon", 1915, 4940, 2085, 5110, "b"),
                    ("m1", 415, 4895, 2145, 5155, "b"),
                    ("npc", -2315, 4840, 2315, 5210, ""),
                    ("nplus", -2810, -125, 2810, 2600, ""),
                    ("pplus", -2810, 2600, 2810, 3510, ""),
                    ("nplus", -2810, 3510, 2810, 4770, ""),
                ],
                dummies: &[],
                instances: &[],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("X3", (30000, 20000, 180, false), 3)],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[
                    ("contact", -725, 65, -555, 235, "vss"),
                    ("contact", -725, 405, -555, 575, "vss"),
                    ("contact", -725, 745, -555, 915, "vss"),
                    ("contact", -725, 1085, -555, 1255, "vss"),
                    ("contact", -725, 1425, -555, 1595, "vss"),
                    ("contact", -725, 1765, -555, 1935, "vss"),
                    ("li", -725, -15, -555, 2015, "vss"),
                    ("mcon", -725, 15, -555, 185, "vss"),
                    ("mcon", -725, 375, -555, 545, "vss"),
                    ("mcon", -725, 735, -555, 905, "vss"),
                    ("mcon", -725, 1095, -555, 1265, "vss"),
                    ("mcon", -725, 1455, -555, 1625, "vss"),
                    ("mcon", -725, 1815, -555, 1985, "vss"),
                    ("m1", -770, -45, -510, 2045, "vss"),
                    ("poly", -500, -455, 500, 2130, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 555, 65, 725, 235, "x"),
                    ("contact", 555, 405, 725, 575, "x"),
                    ("contact", 555, 745, 725, 915, "x"),
                    ("contact", 555, 1085, 725, 1255, "x"),
                    ("contact", 555, 1425, 725, 1595, "x"),
                    ("contact", 555, 1765, 725, 1935, "x"),
                    ("li", 555, -15, 725, 2015, "x"),
                    ("mcon", 555, 15, 725, 185, "x"),
                    ("mcon", 555, 375, 725, 545, "x"),
                    ("mcon", 555, 735, 725, 905, "x"),
                    ("mcon", 555, 1095, 725, 1265, "x"),
                    ("mcon", 555, 1455, 725, 1625, "x"),
                    ("mcon", 555, 1815, 725, 1985, "x"),
                    ("m1", 510, -45, 770, 2045, "x"),
                    ("diff", -765, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 765, 2000, "x"),
                    ("poly", -500, -455, 500, -185, "x"),
                    ("contact", -255, -405, -85, -235, "x"),
                    ("contact", 85, -405, 255, -235, "x"),
                    ("li", -335, -405, 335, -235, "x"),
                    ("mcon", -265, -405, -95, -235, "x"),
                    ("mcon", 95, -405, 265, -235, "x"),
                    ("m1", -325, -450, 325, -190, "x"),
                    ("npc", -355, -505, 355, -135, ""),
                    ("tap", -2685, 3205, 2685, 3375, "vss"),
                    ("contact", -2465, 3205, -2295, 3375, "vss"),
                    ("contact", -2125, 3205, -1955, 3375, "vss"),
                    ("contact", -1785, 3205, -1615, 3375, "vss"),
                    ("contact", -1445, 3205, -1275, 3375, "vss"),
                    ("contact", -1105, 3205, -935, 3375, "vss"),
                    ("contact", -765, 3205, -595, 3375, "vss"),
                    ("contact", -425, 3205, -255, 3375, "vss"),
                    ("contact", -85, 3205, 85, 3375, "vss"),
                    ("contact", 255, 3205, 425, 3375, "vss"),
                    ("contact", 595, 3205, 765, 3375, "vss"),
                    ("contact", 935, 3205, 1105, 3375, "vss"),
                    ("contact", 1275, 3205, 1445, 3375, "vss"),
                    ("contact", 1615, 3205, 1785, 3375, "vss"),
                    ("contact", 1955, 3205, 2125, 3375, "vss"),
                    ("contact", 2295, 3205, 2465, 3375, "vss"),
                    ("li", -2685, 3205, 2685, 3375, "vss"),
                    ("mcon", -2605, 3205, -2435, 3375, "vss"),
                    ("mcon", -2245, 3205, -2075, 3375, "vss"),
                    ("mcon", -1885, 3205, -1715, 3375, "vss"),
                    ("mcon", -1525, 3205, -1355, 3375, "vss"),
                    ("mcon", -1165, 3205, -995, 3375, "vss"),
                    ("mcon", -805, 3205, -635, 3375, "vss"),
                    ("mcon", -445, 3205, -275, 3375, "vss"),
                    ("mcon", -85, 3205, 85, 3375, "vss"),
                    ("mcon", 275, 3205, 445, 3375, "vss"),
                    ("mcon", 635, 3205, 805, 3375, "vss"),
                    ("mcon", 995, 3205, 1165, 3375, "vss"),
                    ("mcon", 1355, 3205, 1525, 3375, "vss"),
                    ("mcon", 1715, 3205, 1885, 3375, "vss"),
                    ("mcon", 2075, 3205, 2245, 3375, "vss"),
                    ("mcon", 2435, 3205, 2605, 3375, "vss"),
                    ("m1", -2685, 3130, 2685, 3450, "vss"),
                    ("contact", -2645, 4400, -2475, 4570, "vss"),
                    ("contact", -2645, 4060, -2475, 4230, "vss"),
                    ("contact", -2645, 3720, -2475, 3890, "vss"),
                    ("li", -2765, 3640, -2355, 4650, "vss"),
                    ("mcon", -2645, 4240, -2475, 4410, "vss"),
                    ("mcon", -2645, 3880, -2475, 4050, "vss"),
                    ("m1", -2690, 3820, -2430, 4470, "vss"),
                    ("poly", -2420, 3515, -1420, 5160, "a"),
                    ("diff", -2420, 3645, -1420, 4645, ""),
                    ("contact", -1365, 4400, -1195, 4570, "a"),
                    ("contact", -1365, 4060, -1195, 4230, "a"),
                    ("contact", -1365, 3720, -1195, 3890, "a"),
                    ("li", -1485, 3640, -1075, 4650, "a"),
                    ("mcon", -1365, 4240, -1195, 4410, "a"),
                    ("mcon", -1365, 3880, -1195, 4050, "a"),
                    ("m1", -1410, 3820, -1150, 4470, "a"),
                    ("poly", -1140, 3515, -140, 5160, "a"),
                    ("diff", -1140, 3645, -140, 4645, ""),
                    ("contact", -85, 4400, 85, 4570, "vss"),
                    ("contact", -85, 4060, 85, 4230, "vss"),
                    ("contact", -85, 3720, 85, 3890, "vss"),
                    ("li", -205, 3640, 205, 4650, "vss"),
                    ("mcon", -85, 4240, 85, 4410, "vss"),
                    ("mcon", -85, 3880, 85, 4050, "vss"),
                    ("m1", -130, 3820, 130, 4470, "vss"),
                    ("poly", 140, 3515, 1140, 5160, "b"),
                    ("diff", 140, 3645, 1140, 4645, ""),
                    ("contact", 1195, 4400, 1365, 4570, "b"),
                    ("contact", 1195, 4060, 1365, 4230, "b"),
                    ("contact", 1195, 3720, 1365, 3890, "b"),
                    ("li", 1075, 3640, 1485, 4650, "b"),
                    ("mcon", 1195, 4240, 1365, 4410, "b"),
                    ("mcon", 1195, 3880, 1365, 4050, "b"),
                    ("m1", 1150, 3820, 1410, 4470, "b"),
                    ("poly", 1420, 3515, 2420, 5160, "b"),
                    ("diff", 1420, 3645, 2420, 4645, ""),
                    ("contact", 2475, 4400, 2645, 4570, "vss"),
                    ("contact", 2475, 4060, 2645, 4230, "vss"),
                    ("contact", 2475, 3720, 2645, 3890, "vss"),
                    ("li", 2355, 3640, 2765, 4650, "vss"),
                    ("mcon", 2475, 4240, 2645, 4410, "vss"),
                    ("mcon", 2475, 3880, 2645, 4050, "vss"),
                    ("m1", 2430, 3820, 2690, 4470, "vss"),
                    ("diff", -2685, 3645, -2420, 4645, "vss"),
                    ("diff", -1420, 3645, -1140, 4645, "a"),
                    ("diff", -140, 3645, 140, 4645, "vss"),
                    ("diff", 1140, 3645, 1420, 4645, "b"),
                    ("diff", 2420, 3645, 2685, 4645, "vss"),
                    ("poly", -2420, 4890, -140, 5160, "a"),
                    ("contact", -2215, 4940, -2045, 5110, "a"),
                    ("contact", -1875, 4940, -1705, 5110, "a"),
                    ("contact", -1535, 4940, -1365, 5110, "a"),
                    ("contact", -1195, 4940, -1025, 5110, "a"),
                    ("contact", -855, 4940, -685, 5110, "a"),
                    ("contact", -515, 4940, -345, 5110, "a"),
                    ("li", -2295, 4820, -265, 5230, "a"),
                    ("mcon", -2085, 4940, -1915, 5110, "a"),
                    ("mcon", -1725, 4940, -1555, 5110, "a"),
                    ("mcon", -1365, 4940, -1195, 5110, "a"),
                    ("mcon", -1005, 4940, -835, 5110, "a"),
                    ("mcon", -645, 4940, -475, 5110, "a"),
                    ("m1", -2145, 4895, -415, 5155, "a"),
                    ("poly", 140, 4890, 2420, 5160, "b"),
                    ("contact", 345, 4940, 515, 5110, "b"),
                    ("contact", 685, 4940, 855, 5110, "b"),
                    ("contact", 1025, 4940, 1195, 5110, "b"),
                    ("contact", 1365, 4940, 1535, 5110, "b"),
                    ("contact", 1705, 4940, 1875, 5110, "b"),
                    ("contact", 2045, 4940, 2215, 5110, "b"),
                    ("li", 265, 4820, 2295, 5230, "b"),
                    ("mcon", 475, 4940, 645, 5110, "b"),
                    ("mcon", 835, 4940, 1005, 5110, "b"),
                    ("mcon", 1195, 4940, 1365, 5110, "b"),
                    ("mcon", 1555, 4940, 1725, 5110, "b"),
                    ("mcon", 1915, 4940, 2085, 5110, "b"),
                    ("m1", 415, 4895, 2145, 5155, "b"),
                    ("npc", -2315, 4840, 2315, 5210, ""),
                    ("nplus", -2810, -125, 2810, 2600, ""),
                    ("pplus", -2810, 2600, 2810, 3510, ""),
                    ("nplus", -2810, 3510, 2810, 4770, ""),
                ],
                dummies: &[],
                instances: &[],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f38613366646264346531663310011a070a0170100318011a070a0171100318011a070a0178100318011a090a037673731003180322790a01700a01710a037673730a0178122c0a02583112126f757465725f6233393734373636636133651a060a016e1201701a0a0a037673731203767373123b0a0258431211706169725f3533643533333837656363351a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1), ("X1", 2)],
            },
            BlockCase {
                module: "0a11706169725f35336435333338376563633510011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322fb010a01610a01620a037673730a01781a410a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d32523b0a01621201621a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d33523b0a01781201781a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140d00f48e8075001580122220a200a024d310a024d321a120102030405060708090a0b0c0d0e0f10111222020102",
                blocks: &[],
            },
            BlockCase {
                module: "0a126f757465725f62333937343736366361336510011a070a016e100318011a090a0376737310031803224e0a016e0a036f776e0a03767373123f0a0258331211706169725f3533643533333837656363351a060a016112016e1a080a016212036f776e1a0a0a0376737312037673731a080a017812036f776e",
                blocks: &[("X3", 1)],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &[],
        recorded: &[],
        groups: &[Expected::Found {
            group: "X1/X3/M1+M2",
            members: &["X1/X3/M1", "X1/X3/M2"],
            unrelated: true,
            equal: true,
            held: &[
                (
                    "X1/X3/M1",
                    &["p", "vss"],
                    "X1",
                    "",
                    &[
                        Rect {
                            x0: 30140,
                            y0: 55355,
                            x1: 31140,
                            y1: 56355,
                        },
                        Rect {
                            x0: 31420,
                            y0: 55355,
                            x1: 32420,
                            y1: 56355,
                        },
                    ],
                ),
                (
                    "X1/X3/M2",
                    &["X1/own", "vss"],
                    "X1",
                    "",
                    &[
                        Rect {
                            x0: 27580,
                            y0: 55355,
                            x1: 28580,
                            y1: 56355,
                        },
                        Rect {
                            x0: 28860,
                            y0: 55355,
                            x1: 29860,
                            y1: 56355,
                        },
                    ],
                ),
            ],
        }],
        fingers: &[("X1/X3/M1", 2), ("X1/X3/M2", 2)],
    },
    Case {
        name: "dummy_of_a_members_name",
        cells: &[
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[
                    ("XC", (5000, -3000, 0, true), 1),
                    ("X1", (0, 40000, 0, false), 2),
                ],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[
                    ("contact", -725, 65, -555, 235, "vss"),
                    ("contact", -725, 405, -555, 575, "vss"),
                    ("contact", -725, 745, -555, 915, "vss"),
                    ("contact", -725, 1085, -555, 1255, "vss"),
                    ("contact", -725, 1425, -555, 1595, "vss"),
                    ("contact", -725, 1765, -555, 1935, "vss"),
                    ("li", -725, -15, -555, 2015, "vss"),
                    ("mcon", -725, 15, -555, 185, "vss"),
                    ("mcon", -725, 375, -555, 545, "vss"),
                    ("mcon", -725, 735, -555, 905, "vss"),
                    ("mcon", -725, 1095, -555, 1265, "vss"),
                    ("mcon", -725, 1455, -555, 1625, "vss"),
                    ("mcon", -725, 1815, -555, 1985, "vss"),
                    ("m1", -770, -45, -510, 2045, "vss"),
                    ("poly", -500, -455, 500, 2130, "x"),
                    ("diff", -500, 0, 500, 2000, ""),
                    ("contact", 555, 65, 725, 235, "x"),
                    ("contact", 555, 405, 725, 575, "x"),
                    ("contact", 555, 745, 725, 915, "x"),
                    ("contact", 555, 1085, 725, 1255, "x"),
                    ("contact", 555, 1425, 725, 1595, "x"),
                    ("contact", 555, 1765, 725, 1935, "x"),
                    ("li", 555, -15, 725, 2015, "x"),
                    ("mcon", 555, 15, 725, 185, "x"),
                    ("mcon", 555, 375, 725, 545, "x"),
                    ("mcon", 555, 735, 725, 905, "x"),
                    ("mcon", 555, 1095, 725, 1265, "x"),
                    ("mcon", 555, 1455, 725, 1625, "x"),
                    ("mcon", 555, 1815, 725, 1985, "x"),
                    ("m1", 510, -45, 770, 2045, "x"),
                    ("diff", -765, 0, -500, 2000, "vss"),
                    ("diff", 500, 0, 765, 2000, "x"),
                    ("poly", -500, -455, 500, -185, "x"),
                    ("contact", -255, -405, -85, -235, "x"),
                    ("contact", 85, -405, 255, -235, "x"),
                    ("li", -335, -405, 335, -235, "x"),
                    ("mcon", -265, -405, -95, -235, "x"),
                    ("mcon", 95, -405, 265, -235, "x"),
                    ("m1", -325, -450, 325, -190, "x"),
                    ("npc", -355, -505, 355, -135, ""),
                    ("tap", -2685, 3205, 2685, 3375, "vss"),
                    ("contact", -2465, 3205, -2295, 3375, "vss"),
                    ("contact", -2125, 3205, -1955, 3375, "vss"),
                    ("contact", -1785, 3205, -1615, 3375, "vss"),
                    ("contact", -1445, 3205, -1275, 3375, "vss"),
                    ("contact", -1105, 3205, -935, 3375, "vss"),
                    ("contact", -765, 3205, -595, 3375, "vss"),
                    ("contact", -425, 3205, -255, 3375, "vss"),
                    ("contact", -85, 3205, 85, 3375, "vss"),
                    ("contact", 255, 3205, 425, 3375, "vss"),
                    ("contact", 595, 3205, 765, 3375, "vss"),
                    ("contact", 935, 3205, 1105, 3375, "vss"),
                    ("contact", 1275, 3205, 1445, 3375, "vss"),
                    ("contact", 1615, 3205, 1785, 3375, "vss"),
                    ("contact", 1955, 3205, 2125, 3375, "vss"),
                    ("contact", 2295, 3205, 2465, 3375, "vss"),
                    ("li", -2685, 3205, 2685, 3375, "vss"),
                    ("mcon", -2605, 3205, -2435, 3375, "vss"),
                    ("mcon", -2245, 3205, -2075, 3375, "vss"),
                    ("mcon", -1885, 3205, -1715, 3375, "vss"),
                    ("mcon", -1525, 3205, -1355, 3375, "vss"),
                    ("mcon", -1165, 3205, -995, 3375, "vss"),
                    ("mcon", -805, 3205, -635, 3375, "vss"),
                    ("mcon", -445, 3205, -275, 3375, "vss"),
                    ("mcon", -85, 3205, 85, 3375, "vss"),
                    ("mcon", 275, 3205, 445, 3375, "vss"),
                    ("mcon", 635, 3205, 805, 3375, "vss"),
                    ("mcon", 995, 3205, 1165, 3375, "vss"),
                    ("mcon", 1355, 3205, 1525, 3375, "vss"),
                    ("mcon", 1715, 3205, 1885, 3375, "vss"),
                    ("mcon", 2075, 3205, 2245, 3375, "vss"),
                    ("mcon", 2435, 3205, 2605, 3375, "vss"),
                    ("m1", -2685, 3130, 2685, 3450, "vss"),
                    ("contact", -2645, 4400, -2475, 4570, "vss"),
                    ("contact", -2645, 4060, -2475, 4230, "vss"),
                    ("contact", -2645, 3720, -2475, 3890, "vss"),
                    ("li", -2765, 3640, -2355, 4650, "vss"),
                    ("mcon", -2645, 4240, -2475, 4410, "vss"),
                    ("mcon", -2645, 3880, -2475, 4050, "vss"),
                    ("m1", -2690, 3820, -2430, 4470, "vss"),
                    ("poly", -2420, 3515, -1420, 5160, "a"),
                    ("diff", -2420, 3645, -1420, 4645, ""),
                    ("contact", -1365, 4400, -1195, 4570, "a"),
                    ("contact", -1365, 4060, -1195, 4230, "a"),
                    ("contact", -1365, 3720, -1195, 3890, "a"),
                    ("li", -1485, 3640, -1075, 4650, "a"),
                    ("mcon", -1365, 4240, -1195, 4410, "a"),
                    ("mcon", -1365, 3880, -1195, 4050, "a"),
                    ("m1", -1410, 3820, -1150, 4470, "a"),
                    ("poly", -1140, 3515, -140, 5160, "a"),
                    ("diff", -1140, 3645, -140, 4645, ""),
                    ("contact", -85, 4400, 85, 4570, "vss"),
                    ("contact", -85, 4060, 85, 4230, "vss"),
                    ("contact", -85, 3720, 85, 3890, "vss"),
                    ("li", -205, 3640, 205, 4650, "vss"),
                    ("mcon", -85, 4240, 85, 4410, "vss"),
                    ("mcon", -85, 3880, 85, 4050, "vss"),
                    ("m1", -130, 3820, 130, 4470, "vss"),
                    ("poly", 140, 3515, 1140, 5160, "b"),
                    ("diff", 140, 3645, 1140, 4645, ""),
                    ("contact", 1195, 4400, 1365, 4570, "b"),
                    ("contact", 1195, 4060, 1365, 4230, "b"),
                    ("contact", 1195, 3720, 1365, 3890, "b"),
                    ("li", 1075, 3640, 1485, 4650, "b"),
                    ("mcon", 1195, 4240, 1365, 4410, "b"),
                    ("mcon", 1195, 3880, 1365, 4050, "b"),
                    ("m1", 1150, 3820, 1410, 4470, "b"),
                    ("poly", 1420, 3515, 2420, 5160, "b"),
                    ("diff", 1420, 3645, 2420, 4645, ""),
                    ("contact", 2475, 4400, 2645, 4570, "vss"),
                    ("contact", 2475, 4060, 2645, 4230, "vss"),
                    ("contact", 2475, 3720, 2645, 3890, "vss"),
                    ("li", 2355, 3640, 2765, 4650, "vss"),
                    ("mcon", 2475, 4240, 2645, 4410, "vss"),
                    ("mcon", 2475, 3880, 2645, 4050, "vss"),
                    ("m1", 2430, 3820, 2690, 4470, "vss"),
                    ("diff", -2685, 3645, -2420, 4645, "vss"),
                    ("diff", -1420, 3645, -1140, 4645, "a"),
                    ("diff", -140, 3645, 140, 4645, "vss"),
                    ("diff", 1140, 3645, 1420, 4645, "b"),
                    ("diff", 2420, 3645, 2685, 4645, "vss"),
                    ("poly", -2420, 4890, -140, 5160, "a"),
                    ("contact", -2215, 4940, -2045, 5110, "a"),
                    ("contact", -1875, 4940, -1705, 5110, "a"),
                    ("contact", -1535, 4940, -1365, 5110, "a"),
                    ("contact", -1195, 4940, -1025, 5110, "a"),
                    ("contact", -855, 4940, -685, 5110, "a"),
                    ("contact", -515, 4940, -345, 5110, "a"),
                    ("li", -2295, 4820, -265, 5230, "a"),
                    ("mcon", -2085, 4940, -1915, 5110, "a"),
                    ("mcon", -1725, 4940, -1555, 5110, "a"),
                    ("mcon", -1365, 4940, -1195, 5110, "a"),
                    ("mcon", -1005, 4940, -835, 5110, "a"),
                    ("mcon", -645, 4940, -475, 5110, "a"),
                    ("m1", -2145, 4895, -415, 5155, "a"),
                    ("poly", 140, 4890, 2420, 5160, "b"),
                    ("contact", 345, 4940, 515, 5110, "b"),
                    ("contact", 685, 4940, 855, 5110, "b"),
                    ("contact", 1025, 4940, 1195, 5110, "b"),
                    ("contact", 1365, 4940, 1535, 5110, "b"),
                    ("contact", 1705, 4940, 1875, 5110, "b"),
                    ("contact", 2045, 4940, 2215, 5110, "b"),
                    ("li", 265, 4820, 2295, 5230, "b"),
                    ("mcon", 475, 4940, 645, 5110, "b"),
                    ("mcon", 835, 4940, 1005, 5110, "b"),
                    ("mcon", 1195, 4940, 1365, 5110, "b"),
                    ("mcon", 1555, 4940, 1725, 5110, "b"),
                    ("mcon", 1915, 4940, 2085, 5110, "b"),
                    ("m1", 415, 4895, 2145, 5155, "b"),
                    ("npc", -2315, 4840, 2315, 5210, ""),
                    ("nplus", -2810, -125, 2810, 2600, ""),
                    ("pplus", -2810, 2600, 2810, 3510, ""),
                    ("nplus", -2810, 3510, 2810, 4770, ""),
                ],
                dummies: &[
                    "0a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e80750025801",
                ],
                instances: &[],
            },
            CellCase {
                subcell: false,
                external: false,
                shapes: &[],
                dummies: &[],
                instances: &[("X3", (30000, 20000, 180, false), 1)],
            },
        ],
        blocks: &[
            BlockCase {
                module: "0a10746f705f38613366646264346531663310011a070a0170100318011a070a0171100318011a070a0178100318011a090a037673731003180322790a01700a01710a037673730a0178122c0a02583112126f757465725f6233393734373636636133651a060a016e1201701a0a0a037673731203767373123b0a0258431211706169725f3533643533333837656363351a060a01611201701a060a01621201711a0a0a0376737312037673731a060a0178120178",
                blocks: &[("XC", 1), ("X1", 2)],
            },
            BlockCase {
                module: "0a11706169725f35336435333338376563633510011a070a0161100318011a070a0162100318011a070a0178100318011a090a037673731003180322fb010a01610a01620a037673730a01781a410a024d31523b0a01611201611a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d32523b0a01621201621a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140e80748e807500258011a410a024d33523b0a01781201781a0376737322037673732a17736b793133305f66645f70725f5f6e6665745f303176383204636f7265380140d00f48e8075001580122220a200a024d310a024d321a120102030405060708090a0b0c0d0e0f10111222020102",
                blocks: &[],
            },
            BlockCase {
                module: "0a126f757465725f62333937343736366361336510011a070a016e100318011a090a0376737310031803224e0a016e0a036f776e0a03767373123f0a0258331211706169725f3533643533333837656363351a060a016112016e1a080a016212036f776e1a0a0a0376737312037673731a080a017812036f776e",
                blocks: &[("X3", 1)],
            },
        ],
        cell: 0,
        block: 0,
        by_rows: &[],
        recorded: &[],
        groups: &[
            Expected::Found {
                group: "X1/X3/M1+M2",
                members: &["X1/X3/M1", "X1/X3/M2"],
                unrelated: true,
                equal: true,
                held: &[
                    ("X1/X3/M1", &["p", "vss"], "X1", "", &[]),
                    (
                        "X1/X3/M2",
                        &["X1/own", "vss"],
                        "X1",
                        "",
                        &[
                            Rect {
                                x0: 27580,
                                y0: 55355,
                                x1: 28580,
                                y1: 56355,
                            },
                            Rect {
                                x0: 28860,
                                y0: 55355,
                                x1: 29860,
                                y1: 56355,
                            },
                        ],
                    ),
                ],
            },
            Expected::Found {
                group: "XC/M1+M2",
                members: &["XC/M1", "XC/M2"],
                unrelated: true,
                equal: true,
                held: &[
                    ("XC/M1", &["p", "vss"], "XC", "", &[]),
                    (
                        "XC/M2",
                        &["q", "vss"],
                        "XC",
                        "",
                        &[
                            Rect {
                                x0: 5140,
                                y0: -7645,
                                x1: 6140,
                                y1: -6645,
                            },
                            Rect {
                                x0: 6420,
                                y0: -7645,
                                x1: 7420,
                                y1: -6645,
                            },
                        ],
                    ),
                ],
            },
        ],
        fingers: &[("XC/M1", 2), ("XC/M2", 2), ("X1/X3/M1", 2), ("X1/X3/M2", 2)],
    },
];
