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
        },
        Called {
            at: None,
            part: Ok(named("a", &part("a", &[]))),
            cells: Ok(named("a cells", &cells)),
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
