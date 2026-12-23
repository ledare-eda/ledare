// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use rows_placing::Unplaced;

const BLOCK: &str = "//ledare/tests/stick_block_test:drawn";

#[test]
fn the_rows_that_cant_be_placed_are_their_own_words_and_their_subcell() {
    // The rows themselves, the block's and a subcell's: their own words,
    // which the Python's `DiagramError` held as its diagnostics, of the
    // subcell whose rows they are, of their kind, never of their words.
    for subcell in [None, Some("ringed")] {
        let found = Unplaced {
            form: Form::Diagram,
            block: BLOCK.to_string(),
            subcell: subcell.map(str::to_string),
            words: "drawn.stk:7: why\n".to_string(),
        };
        assert_eq!(
            parts(Failure::from(Failed::Unplaced(found))),
            Parts::Unplaced {
                diagnostics: "drawn.stk:7: why\n".to_string(),
                subcell: subcell.unwrap_or_default().to_string(),
            }
        );
    }
}

#[test]
fn a_refusal_before_the_rows_are_placed_is_of_its_class() {
    // A LayoutError's, as of the parameters' single cuts, and a
    // ValueError's own, as of a pin's place of no whole nm, or the rules'
    // TechError: each its class and its words.
    let single_cuts = format!("{BLOCK}: its parameters state single cuts (`single_cuts`)");
    assert_eq!(
        parts(Failure::from(Failed::Refused(single_cuts.clone()))),
        Parts::Refused("LayoutError", single_cuts)
    );
    let place = "0.0005 um is not a whole number of nanometers".to_string();
    assert_eq!(
        parts(Failure::from(Failed::RefusedAs(
            "ValueError",
            place.clone()
        ))),
        Parts::Refused("ValueError", place)
    );
    assert_eq!(
        parts(Failure::from(Failed::RefusedAs(
            "TechError",
            "no m9".to_string()
        ))),
        Parts::Refused("TechError", "no m9".to_string())
    );
}

#[test]
fn an_error_of_another_class_is_its_class_and_its_words() {
    assert_eq!(
        parts(Failure::from(Failed::Raised(
            "KeyError",
            "'M9'".to_string()
        ))),
        Parts::Raised("KeyError", "'M9'".to_string())
    );
}

/// A subcell given as bytes: its directory's path and name, where it came
/// by one, its part and its cells, each as read, or the words of its
/// failure to read.
type GivenSubcell = (
    Option<(String, String)>,
    Result<Vec<u8>, String>,
    Result<Vec<u8>, String>,
);

/// A `Source` of bytes, each input empty but those given: each child's
/// cells as read, or the words of its failure to read, and each subcell's
/// part and cells so.
#[derive(Default)]
struct Given {
    text: Vec<u8>,
    descriptors: Vec<u8>,
    cells: Vec<Result<Vec<u8>, String>>,
    part: Option<Vec<u8>>,
    subcells: Vec<GivenSubcell>,
}

fn named(name: &str, bytes: &[u8]) -> Named {
    Named {
        name: name.to_string(),
        bytes: bytes.to_vec(),
    }
}

/// `given` named `name`, or its failure to read.
fn read(given: &Result<Vec<u8>, String>, name: &str) -> Result<Named, Failed> {
    match given {
        Ok(bytes) => Ok(named(name, bytes)),
        Err(words) => Err(Failed::Unreadable(words.clone())),
    }
}

impl Source for Given {
    fn form(&self) -> Form {
        Form::Diagram
    }
    fn block(&self) -> &str {
        BLOCK
    }
    fn parameters_text(&self) -> Result<Named, Failed> {
        Ok(named("p.txtpb", &self.text))
    }
    fn descriptors(&self) -> Result<Named, Failed> {
        Ok(named("d.binpb", &self.descriptors))
    }
    fn parameters(&self) -> Result<Named, Failed> {
        Ok(named("p.binpb", &[]))
    }
    fn cells(&self) -> Box<dyn Iterator<Item = Result<Named, Failed>> + '_> {
        Box::new(
            self.cells
                .iter()
                .enumerate()
                .map(|(k, given)| read(given, &format!("cells_{k}.binpb"))),
        )
    }
    fn part(&self) -> Result<Option<Named>, Failed> {
        Ok(self.part.as_ref().map(|p| named("part.binpb", p)))
    }
    fn subcells(&self) -> Box<dyn Iterator<Item = Result<Called, Failed>> + '_> {
        Box::new(self.subcells.iter().map(|(at, part, cells)| {
            Ok(Called {
                at: at.clone(),
                part: read(part, "callee.binpb"),
                cells: read(cells, "cells.binpb"),
                interface: None,
            })
        }))
    }
    fn circuit(&self) -> Result<Named, Failed> {
        Ok(named("c.binpb", &[]))
    }
    fn pdk_descriptor(&self) -> Result<Named, Failed> {
        Ok(named("pdk.binpb", &[]))
    }
    fn declarations(&self) -> Result<Named, Failed> {
        Ok(named("declarations.binpb", &[]))
    }
    fn statements(&self) -> Result<Named, Failed> {
        Ok(named("statements.binpb", &[]))
    }
}

#[test]
fn an_input_that_doesnt_read_is_named_in_its_turn() {
    // The parameters' header first, then the descriptors, each named as
    // its source names it, as place_rows names a file by its path.
    let headless = Given::default();
    assert_eq!(
        placed(&headless).err(),
        Some(Failure::Placing(Failed::Refused(
            "p.txtpb has no `# proto-message:` header".to_string()
        )))
    );
    let undecoded = Given {
        text: b"# proto-message: t.P\n".to_vec(),
        descriptors: vec![0xff],
        ..Given::default()
    };
    assert!(matches!(
        placed(&undecoded),
        Err(Failure::Placing(Failed::Unreadable(words))) if words.starts_with("d.binpb: ")
    ));
    assert_eq!(
        parts(Failure::from(Failed::Unreadable("gone".to_string()))),
        Parts::Unread("gone".to_string())
    );
}

/// A descriptor set of one file, t.proto, of one message, `t.P`, of no
/// fields, as protoc writes it.
const ONE_MESSAGE: &[u8] = &[
    0x0a, 0x11, // file, 17 bytes
    0x0a, 0x07, b't', b'.', b'p', b'r', b'o', b't', b'o', // name
    0x12, 0x01, b't', // package
    0x22, 0x03, 0x0a, 0x01, b'P', // message_type { name }
];

#[test]
fn each_childs_cells_are_read_and_decoded_in_their_turn() {
    // A truncated first child's cells and a second that doesn't read: the
    // first's, as place_rows read and decoded each in turn (Sol's second
    // Commit 9fa4d1a6b).
    let given = Given {
        text: b"# proto-message: t.P\n".to_vec(),
        descriptors: ONE_MESSAGE.to_vec(),
        cells: vec![Ok(vec![0x0a]), Err("cells_1.binpb: gone".to_string())],
        ..Given::default()
    };
    assert!(matches!(
        placed(&given),
        Err(Failure::Placing(Failed::Unreadable(words))) if words.starts_with("cells_0.binpb: ")
    ));
    // The first read and decoded, the second's own failure.
    let given = Given {
        cells: vec![
            Ok(Library::default().encode_to_vec()),
            Err("cells_1.binpb: gone".to_string()),
        ],
        ..given
    };
    assert_eq!(
        placed(&given).err(),
        Some(Failure::Placing(Failed::Unreadable(
            "cells_1.binpb: gone".to_string()
        )))
    );
}

#[test]
fn the_pdks_rules_that_make_no_tech_are_said_as_before() {
    // place_rows says them as an input that doesn't read, as it did; a
    // drawer raises a TechError's words as the LayoutError that the
    // Python's `Layout` raised of its `Tech`, and an error of another class
    // as itself (Sol's second commit 9fa4d1a6b).
    let words = "gf180mcuD's descriptor's temperature of a column of electromigration limits, \
                 in °C: a quantity without its value";
    let rules = || Failure::Rules(tech::Error::Rules(words.to_string()));
    assert_eq!(
        parts(rules()),
        Parts::Refused("LayoutError", words.to_string())
    );
    assert_eq!(
        rules().failed(),
        Failed::Unreadable(format!("the PDK's rules: Rules({words:?})"))
    );
    assert_eq!(
        parts(Failure::Rules(tech::Error::NoGrid)),
        Parts::Raised(
            "ZeroDivisionError",
            "integer division or modulo by zero".to_string()
        )
    );
}

fn part(name: &str, calls: &[&str]) -> Vec<u8> {
    Part {
        name: name.to_string(),
        subcells: calls.iter().map(|c| c.to_string()).collect(),
        ..Default::default()
    }
    .encode_to_vec()
}

#[test]
fn the_subcells_are_sorted_and_held_to_their_directory_and_their_caller() {
    let cells = Library::default().encode_to_vec();
    // Sorted by name, whatever order they are given in.
    let given = vec![
        Called {
            at: None,
            part: Ok(named("b", &part("b", &[]))),
            cells: Ok(named("b cells", &cells)),
            interface: None,
        },
        Called {
            at: None,
            part: Ok(named("a", &part("a", &[]))),
            cells: Ok(named("a cells", &cells)),
            interface: None,
        },
    ];
    let found = subcells(given.into_iter().map(Ok), None).expect("two subcells");
    let names: Vec<&str> = found
        .iter()
        .map(|s| s.part.as_option().map_or("", |p| p.name.as_str()))
        .collect();
    assert_eq!(names, ["a", "b"]);
    // A part named after another directory than its own.
    // Its part checked before its cells are read, as place_rows did.
    let misnamed = vec![Called {
        at: Some(("subcells/level_1/b".to_string(), "b".to_string())),
        part: Ok(named("p", &part("a", &[]))),
        cells: Err(Failed::Unreadable("c: gone".to_string())),
        interface: None,
    }];
    assert_eq!(
        subcells(misnamed.into_iter().map(Ok), None),
        Err(Failed::Unreadable(
            "subcells/level_1/b: the part of 'a', in b's directory".to_string()
        ))
    );
    // A subcell's callees, each that its part names, once, and no other.
    let caller = Part::decode_from_slice(&part("outer", &["a", "b"])).expect("a part");
    let one = vec![Called {
        at: None,
        part: Ok(named("a", &part("a", &[]))),
        cells: Ok(named("c", &cells)),
        interface: None,
    }];
    assert_eq!(
        subcells(one.into_iter().map(Ok), Some(&caller)),
        Err(Failed::Unreadable(
            "the subcell outer calls [\"a\", \"b\"], whose parts and cells are given a \
             --callee each, but those given are of [\"a\"]"
                .to_string()
        ))
    );
}

#[test]
fn schematic_bindings_resolve_identical_geometry_by_explicit_field_and_reject_wrong_field() {
    use cell_rust_proto::ledare::{Cell, Geometry, Rect, Shape, cell};
    use cell_tree::Tree;
    use circuit_rust_proto::ledare::{Instance, Module, Netlist, Package, module};
    use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};
    use physical_interface_rust_proto::ledare::{
        CanonicalRegion, InterfaceIdentity, InterfacePin, InterfacePort, PhysicalInterface,
        RegionSlab, YInterval,
    };
    use placement_rust_proto::ledare::rows::{
        Declarations, DeclaredFrame, DeclaredRow, Instances, declared_row,
    };
    use rows::text::Value;

    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let pdk_path = runfiles::rlocation!(runfiles, std::env::var("GF180MCUD").expect("GF180MCUD"))
        .expect("pdk path");
    let pdk_bytes = std::fs::read(pdk_path).expect("pdk bytes");

    let unit_lib = Library {
        cells: vec![Cell {
            name: "unit".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(Rect {
                        x0: 0,
                        y0: 0,
                        x1: 1000,
                        y1: 1000,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        top: "unit".to_string(),
        pdk: "gf180mcuD".to_string(),
        ..Default::default()
    };
    let unit_bytes = unit_lib.encode_to_vec();
    let tree = Tree::read(unit_bytes.clone()).expect("tree");
    let fp = physical_interface::top_cell_fingerprint(&tree).expect("fingerprint");

    let pdk_digest =
        physical_interface::validate_pdk_descriptor(&pdk_bytes, "gf180mcuD").expect("pdk digest");
    let make_iface = |target: &str,
                      field: &str,
                      can_leave_open: bool,
                      rules_digest: &str|
     -> (Vec<u8>, Vec<u8>) {
        let iface = PhysicalInterface {
            format_version: physical_interface::FORMAT_VERSION,
            semantics_version: physical_interface::SEMANTICS_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                target_label: target.to_string(),
                top_cell: "unit".to_string(),
                pdk: "gf180mcuD".to_string(),
                pdk_rules_digest: rules_digest.to_string(),
                cell_fingerprint: fp.clone(),
                declarations_digest: format!("decl-{field}"),
                unchecked: false,
                ..Default::default()
            }),
            outline: MessageField::some(Rect {
                x0: 0,
                y0: 0,
                x1: 1000,
                y1: 1000,
                ..Default::default()
            }),
            ports: vec![InterfacePort {
                name: "a".to_string(),
                can_leave_open,
                pins: vec![InterfacePin {
                    key: "a:0".to_string(),
                    layer: "m1".to_string(),
                    region: MessageField::some(CanonicalRegion {
                        slabs: vec![RegionSlab {
                            x0: 0,
                            x1: 1000,
                            y_intervals: vec![YInterval {
                                y0: 0,
                                y1: 1000,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let expected = physical_interface::expected_identity_of(&iface).expect("expected");
        (iface.encode_to_vec(), expected.encode_to_vec())
    };
    let (primary_iface, primary_expected) =
        make_iface("//pkg:unit_a", "primary", false, &pdk_digest);
    let (alt_iface, alt_expected) = make_iface("//pkg:unit_b", "alternate", true, &pdk_digest);

    let circuit = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "unit".to_string(),
                ..Default::default()
            },
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "unit".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
    .encode_to_vec();

    let decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Instances(Box::new(Instances {
                    left: vec!["X1".to_string()],
                    name: MessageField::some(rows::messages::value_message(&Value::Str(
                        "stages".to_string(),
                    ))),
                    source: Some("b.stk:3".to_string()),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();

    struct BoundSource {
        pdk: Vec<u8>,
        circuit: Vec<u8>,
        decls: Vec<u8>,
        cells: Vec<Vec<u8>>,
        bindings: Option<Vec<u8>>,
        child_bindings: Vec<(String, String, Vec<u8>, Vec<u8>)>,
    }
    impl Source for BoundSource {
        fn form(&self) -> Form {
            Form::Diagram
        }
        fn block(&self) -> &str {
            BLOCK
        }
        fn parameters_text(&self) -> Result<Named, Failed> {
            Ok(named("p.txtpb", b"# proto-message: t.P\n"))
        }
        fn descriptors(&self) -> Result<Named, Failed> {
            Ok(named("d.binpb", ONE_MESSAGE))
        }
        fn parameters(&self) -> Result<Named, Failed> {
            Ok(named("p.binpb", &[]))
        }
        fn cells(&self) -> Box<dyn Iterator<Item = Result<Named, Failed>> + '_> {
            Box::new(
                self.cells
                    .iter()
                    .enumerate()
                    .map(|(k, b)| Ok(named(&format!("c_{k}.binpb"), b))),
            )
        }
        fn part(&self) -> Result<Option<Named>, Failed> {
            Ok(None)
        }
        fn subcells(&self) -> Box<dyn Iterator<Item = Result<Called, Failed>> + '_> {
            Box::new(std::iter::empty())
        }
        fn circuit(&self) -> Result<Named, Failed> {
            Ok(named("circuit.binpb", &self.circuit))
        }
        fn bindings(&self) -> Result<Option<Named>, Failed> {
            Ok(self.bindings.as_ref().map(|b| named("bindings.binpb", b)))
        }
        fn child_bindings(
            &self,
        ) -> Box<dyn Iterator<Item = Result<ChildBindingSpec, Failed>> + '_> {
            Box::new(self.child_bindings.iter().map(|(f, t, i, e)| {
                Ok(ChildBindingSpec {
                    field: f.clone(),
                    target_label: t.clone(),
                    interface: Some(Ok(named("iface.binpb", i))),
                    expected_identity: Some(Ok(named("expected.binpb", e))),
                })
            }))
        }
        fn pdk_descriptor(&self) -> Result<Named, Failed> {
            Ok(named("pdk.binpb", &self.pdk))
        }
        fn declarations(&self) -> Result<Named, Failed> {
            Ok(named("decls.binpb", &self.decls))
        }
        fn statements(&self) -> Result<Named, Failed> {
            Ok(named("stmts.binpb", &[]))
        }
    }

    // Two identical-geometry children with differing policies resolve unambiguously via X1 -> primary.
    let ok_src = BoundSource {
        pdk: pdk_bytes.clone(),
        circuit: circuit.clone(),
        decls: decls.clone(),
        cells: vec![unit_bytes.clone(), unit_bytes.clone()],
        bindings: Some(
            SchematicBindings {
                module: "top".to_string(),
                instances: vec![InstanceBinding {
                    name: "X1".to_string(),
                    child_field: "primary".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .encode_to_vec(),
        ),
        child_bindings: vec![
            (
                "primary".to_string(),
                "//pkg:unit_a".to_string(),
                primary_iface.clone(),
                primary_expected.clone(),
            ),
            (
                "alternate".to_string(),
                "//pkg:unit_b".to_string(),
                alt_iface,
                alt_expected,
            ),
        ],
    };
    let placed_ok = placed(&ok_src).expect("explicit field resolves unambiguously");
    assert_eq!(placed_ok.request.cells.len(), 1);
    assert_eq!(placed_ok.request.cells[0].top, "unit");

    // Wrong field name in SchematicBindings fails loudly instead of falling back to of_module.
    let bad_src = BoundSource {
        pdk: pdk_bytes.clone(),
        circuit: circuit.clone(),
        decls: decls.clone(),
        cells: vec![unit_bytes.clone()],
        bindings: Some(
            SchematicBindings {
                module: "top".to_string(),
                instances: vec![InstanceBinding {
                    name: "X1".to_string(),
                    child_field: "wrong_field".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .encode_to_vec(),
        ),
        child_bindings: vec![(
            "primary".to_string(),
            "//pkg:unit_a".to_string(),
            primary_iface.clone(),
            primary_expected.clone(),
        )],
    };
    let Err(Failure::Placing(Failed::Refused(err))) = placed(&bad_src) else {
        panic!("wrong child_field must be refused");
    };
    assert!(err.contains("wrong_field"), "{err}");

    // Checked child interface published under a modified GF180 PDK descriptor is rejected.
    let mut modified_pdk: Pdk = build_decode::decode(&pdk_bytes).expect("pdk");
    modified_pdk.grid_nm += 5;
    let modified_digest =
        physical_interface::validate_pdk_descriptor(&modified_pdk.encode_to_vec(), "gf180mcuD")
            .expect("modified digest");
    assert_ne!(modified_digest, pdk_digest);
    let (stale_iface, stale_expected) =
        make_iface("//pkg:unit_a", "primary", false, &modified_digest);
    let stale_src = BoundSource {
        pdk: pdk_bytes.clone(),
        circuit: circuit.clone(),
        decls: decls.clone(),
        cells: vec![unit_bytes.clone()],
        bindings: ok_src.bindings.clone(),
        child_bindings: vec![(
            "primary".to_string(),
            "//pkg:unit_a".to_string(),
            stale_iface,
            stale_expected,
        )],
    };
    let Err(Failure::Placing(Failed::Refused(err))) = placed(&stale_src) else {
        panic!("stale pdk_rules_digest must be refused at placement");
    };
    assert!(err.contains("pdk_rules_digest"), "{err}");

    // Even when SchematicBindings is omitted (unqualified of_module), a mutated checked
    // interface (can_leave_open flipped while keeping original expectation) is refused.
    let mut mutated_iface_msg: PhysicalInterface =
        build_decode::decode(&primary_iface).expect("iface");
    mutated_iface_msg.ports[0].can_leave_open = true;
    let unqual_mutated_src = BoundSource {
        pdk: pdk_bytes.clone(),
        circuit: circuit.clone(),
        decls: decls.clone(),
        cells: vec![unit_bytes.clone()],
        bindings: None,
        child_bindings: vec![(
            "primary".to_string(),
            "//pkg:unit_a".to_string(),
            mutated_iface_msg.encode_to_vec(),
            primary_expected.clone(),
        )],
    };
    let Err(Failure::Placing(Failed::Refused(err))) = placed(&unqual_mutated_src) else {
        panic!("unqualified lookup must reject mutated checked interface");
    };
    assert!(err.contains("interface_digest"), "{err}");

    // Unqualified empty-field 4-part checked binding (hand-built block without occurrence bindings)
    // validates cleanly when valid and fails when tampered or stale.
    let unqual_valid_src = BoundSource {
        pdk: pdk_bytes.clone(),
        circuit: circuit.clone(),
        decls: decls.clone(),
        cells: vec![unit_bytes.clone()],
        bindings: None,
        child_bindings: vec![(
            String::new(),
            "//pkg:unit_a".to_string(),
            primary_iface.clone(),
            primary_expected.clone(),
        )],
    };
    let placed_unqual = placed(&unqual_valid_src).expect("empty-field checked binding succeeds");
    assert_eq!(placed_unqual.request.cells.len(), 1);

    let unqual_empty_tampered_src = BoundSource {
        pdk: pdk_bytes.clone(),
        circuit: circuit.clone(),
        decls: decls.clone(),
        cells: vec![unit_bytes.clone()],
        bindings: None,
        child_bindings: vec![(
            String::new(),
            "//pkg:unit_a".to_string(),
            mutated_iface_msg.encode_to_vec(),
            primary_expected,
        )],
    };
    let Err(Failure::Placing(Failed::Refused(err))) = placed(&unqual_empty_tampered_src) else {
        panic!("empty-field tampered checked binding must be refused");
    };
    assert!(err.contains("interface_digest"), "{err}");

    // Parent with two distinct unambiguous modules (`unit_a`, `unit_b`), SchematicBindings
    // naming child fields, and unqualified `--cells` (no child_bindings) succeeds cleanly.
    let unit_b_lib = Library {
        top: "unit_b".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "unit_b".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(Rect {
                        x0: 0,
                        y0: 0,
                        x1: 1200,
                        y1: 1000,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let two_mod_circuit = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "unit".to_string(),
                ..Default::default()
            },
            Module {
                name: "unit_b".to_string(),
                ..Default::default()
            },
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![
                        Instance {
                            name: "X1".to_string(),
                            module: "unit".to_string(),
                            ..Default::default()
                        },
                        Instance {
                            name: "X2".to_string(),
                            module: "unit_b".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
    .encode_to_vec();
    let two_mod_decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Instances(Box::new(Instances {
                    left: vec!["X1".to_string(), "X2".to_string()],
                    name: MessageField::some(rows::messages::value_message(&Value::Str(
                        "stages".to_string(),
                    ))),
                    source: Some("b.stk:3".to_string()),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();
    let two_mod_bindings = SchematicBindings {
        module: "top".to_string(),
        instances: vec![
            InstanceBinding {
                name: "X1".to_string(),
                child_field: "first".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "X2".to_string(),
                child_field: "second".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
    .encode_to_vec();
    let two_mod_unqual_src = BoundSource {
        pdk: pdk_bytes,
        circuit: two_mod_circuit,
        decls: two_mod_decls,
        cells: vec![unit_bytes, unit_b_lib.encode_to_vec()],
        bindings: Some(two_mod_bindings),
        child_bindings: vec![],
    };
    let placed_two = placed(&two_mod_unqual_src)
        .expect("SchematicBindings with unqualified unambiguous cells must succeed");
    assert_eq!(placed_two.request.cells.len(), 2);
}
