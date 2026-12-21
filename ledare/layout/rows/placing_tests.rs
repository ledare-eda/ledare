// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Mosfet, Netlist, Polarity, Port, SymmetryPair, device, intent,
    module,
};
use parameters_rust_proto::ledare as parameters;
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use rows::declarations::{CellRow, Half, Meet, Pins, Taps, Transistors};
use rows::messages::row_message;
use rows::native::Native;
use rows::text::Value as RowValue;
use statements_rust_proto::ledare::{Statement, statement};

const BLOCK: &str = "//ledare/tests/stick_block_test:drawn";

/// A file of the test's runfiles, by the environment variable that holds
/// its rlocation path.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the file's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).expect("the file's bytes")
}

/// The descriptors of layout_test.proto's parameters, which state single
/// cuts, least enclosures and pins, in one field or two.
fn pool() -> Arc<DescriptorPool> {
    Arc::new(DescriptorPool::decode(&runfile("STATED")).expect("the descriptors decode"))
}

/// A tag and a length-delimited value of field `number`.
fn field(number: u32, bytes: &[u8]) -> Vec<u8> {
    let mut found = Vec::new();
    for mut value in [u64::from(number << 3 | 2), bytes.len() as u64] {
        while value >= 0x80 {
            found.push((value as u8) | 0x80);
            value >>= 7;
        }
        found.push(value as u8);
    }
    found.extend_from_slice(bytes);
    found
}

/// The parameters message `name` of layout_test.proto, of the fields
/// `fields`, each a field number and a message's bytes.
fn parameters(name: &str, fields: &[(u32, Vec<u8>)]) -> DynamicMessage {
    let mut found = DynamicMessage::new_by_name(pool(), &format!("ledare.layout_test.{name}"))
        .expect("the message is in the descriptors");
    let bytes: Vec<u8> = fields
        .iter()
        .flat_map(|(number, bytes)| field(*number, bytes))
        .collect();
    found.merge(&bytes).expect("the parameters decode");
    found
}

fn single_cuts(nets: &[&str], why: Option<&str>) -> Vec<u8> {
    parameters::SingleCuts {
        nets: nets.iter().map(|n| n.to_string()).collect(),
        why: why.map(str::to_string),
        ..Default::default()
    }
    .encode_to_vec()
}

fn declined(devices: &[&str], why: &str) -> Vec<u8> {
    parameters::NoMatchedEnclosures {
        devices: devices.iter().map(|d| d.to_string()).collect(),
        why: Some(why.to_string()),
        ..Default::default()
    }
    .encode_to_vec()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|i| i.to_string()).collect()
}

fn mos(name: &str, [d, g, s, b]: [&str; 4]) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            cell: "nfet_03v3".to_string(),
            device_class: "core".to_string(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// A package of one module, "cell", the top, of transistors `devices`,
/// with `intents`.
fn package(ports: &[&str], devices: Vec<Device>, nets: &[&str], intents: Vec<Intent>) -> Package {
    let module = Module {
        name: "cell".to_string(),
        ports: ports
            .iter()
            .map(|port| Port {
                name: port.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(
            Netlist {
                nets: strings(nets),
                devices,
                intents,
                ..Default::default()
            }
            .into(),
        ),
        ..Default::default()
    };
    Package {
        modules: vec![module],
        top: "cell".to_string(),
        ..Default::default()
    }
}

/// A pair, M1 and M2, on its tail, M0, with `intents`.
fn intended(intents: Vec<Intent>) -> Package {
    package(
        &["inp", "inn", "outp", "outn", "vb", "vss"],
        vec![
            mos("M1", ["outn", "inp", "tail", "vss"]),
            mos("M2", ["outp", "inn", "tail", "vss"]),
            mos("M0", ["tail", "vb", "vss", "vss"]),
        ],
        &["inp", "inn", "outp", "outn", "vb", "vss", "tail"],
        intents,
    )
}

/// A pair, M1 and M2, on its tail, M0.
fn pair() -> Package {
    intended(Vec::new())
}

/// The pair, its two transistors a matched group.
fn matched() -> Package {
    intended(vec![Intent {
        kind: Some(intent::Kind::from(MatchGroup {
            members: strings(&["M1", "M2"]),
            ..Default::default()
        })),
        ..Default::default()
    }])
}

fn row(name: &str, left: &[&str], right: Option<&[&str]>) -> Native {
    Native::Cell(CellRow::Transistors(Transistors {
        name: name.to_string(),
        left: strings(left),
        right: right.map(strings),
        marks: Vec::new(),
        sd: RowValue::from("up"),
        dummies: RowValue::Int(0),
        butted: RowValue::Bool(false),
        source: Some(format!("drawn.stk:{}", name.len())),
    }))
}

fn tap(net: &str) -> Native {
    Native::Cell(CellRow::Taps(Taps {
        name: net.to_string(),
        source: Some("drawn.stk:9".to_string()),
        ..Taps::on(net)
    }))
}

fn declarations(rows: &[Native]) -> Declarations {
    Declarations {
        frames: vec![message::DeclaredFrame {
            rows: rows.iter().map(row_message).collect(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The rows of `declarations` of `package` placed on gf180mcuD, at
/// `parameters` (none stated where None), with `statements`.
fn place(
    package: &Package,
    declarations: &Declarations,
    parameters: Option<DynamicMessage>,
    statements: Vec<Statement>,
) -> Result<Rows, Failed> {
    place_with(package, declarations, parameters, statements, &[])
}

/// A `ledare.EdgePin` of port `port` at `um`, a `ledare.Length`'s `um`.
fn pin(port: &str, um: f64) -> Vec<u8> {
    let mut length = vec![0x11];
    length.extend_from_slice(&um.to_le_bytes());
    let mut found = field(1, port.as_bytes());
    found.extend(field(2, &length));
    found
}

/// [`place`]'s rows of a subcell's, whose part is `part`, where given.
fn place_of(
    package: &Package,
    declarations: &Declarations,
    parameters: DynamicMessage,
    part: Option<&Part>,
) -> Result<Rows, Failed> {
    placement(
        &Inputs {
            block: BLOCK,
            parameters: &parameters,
            package,
            tech: &tech(),
            declarations,
            statements: &Statements::default(),
            part,
            form: Form::Diagram,
        },
        Carried {
            cells: Vec::new(),
            modules: true,
            subcells: Vec::new(),
            child_interfaces: Vec::new(),
        },
    )
    .map(rows_of)
}

/// gf180mcuD's rules.
fn tech() -> Tech {
    let rules = Pdk::decode_from_slice(&runfile("GF180MCUD")).expect("the descriptor decodes");
    Tech::new(rules).expect("the rules are read")
}

/// The rows that `placement` placed.
fn rows_of(placement: Placement) -> Rows {
    placement
        .placed
        .rows
        .as_option()
        .cloned()
        .unwrap_or_default()
}

/// The part of a subcell `core` that owns `devices`.
fn core(devices: &[&str]) -> Part {
    Part {
        name: "core".to_string(),
        devices: strings(devices),
        ports: strings(&["inn", "inp", "outn", "outp", "tail", "vb", "vss"]),
        ..Default::default()
    }
}

#[test]
fn a_subcells_rows_are_placed_without_the_blocks_stated_pins() {
    // A pin that the block's parameters state at 0.5 nm, no whole number:
    // the block's rows are refused it, and a subcell's, whose pins are its
    // part's ports, aren't.
    let declared = declarations(&[row("tail", &["M0"], None), tap("vss")]);
    let pinned = || parameters("Pinned", &[(1, pin("vb", 0.0005))]);
    assert_eq!(
        place_of(&pair(), &declared, pinned(), None),
        Err(Failed::RefusedAs(
            "ValueError",
            "0.0005 um is not a whole number of nanometers".to_string()
        ))
    );
    assert!(place_of(&pair(), &declared, pinned(), Some(&core(&["M0"]))).is_ok());
}

#[test]
fn a_subcells_rows_are_checked_against_the_whole_circuits_pairs() {
    // The schematic pairs M1 with M2, and the subcell's rows mirror M1 to
    // M0: refused, as the block's rows would be, its part a cut of the
    // circuit, whose pairs it is checked against.
    let package = intended(vec![Intent {
        kind: Some(intent::Kind::from(SymmetryPair {
            a: "M1".to_string(),
            b: "M2".to_string(),
            ..Default::default()
        })),
        ..Default::default()
    }]);
    let declared = declarations(&[
        row("core", &["M1"], Some(&["M0"])),
        row("other", &["M2"], None),
        tap("vss"),
    ]);
    let part = core(&["M0", "M1", "M2"]);
    let Err(Failed::Unplaced(found)) =
        place_of(&package, &declared, parameters("Pinned", &[]), Some(&part))
    else {
        panic!("a subcell's rows that mirror a pair to the wrong image are placed");
    };
    let words = found.said();
    assert!(
        words.contains("M1 is mirrored to M0, but the schematic pairs it with M2"),
        "{words}"
    );
}

/// [`place`]'s rows, with the children's `cells`.
fn place_with(
    package: &Package,
    declarations: &Declarations,
    parameters: Option<DynamicMessage>,
    statements: Vec<Statement>,
    cells: &[Library],
) -> Result<Rows, Failed> {
    let parameters = parameters.unwrap_or_else(|| self::parameters("Pinned", &[]));
    placement(
        &Inputs {
            block: BLOCK,
            parameters: &parameters,
            package,
            tech: &tech(),
            declarations,
            statements: &Statements {
                statements,
                ..Default::default()
            },
            part: None,
            form: Form::Diagram,
        },
        Carried {
            cells: cells.to_vec(),
            modules: true,
            subcells: Vec::new(),
            child_interfaces: Vec::new(),
        },
    )
    .map(rows_of)
}

/// testdata/cells_circuit.txtpb's package, its top a layout of instances.
fn placing() -> Package {
    Package::decode_from_slice(&runfile("CELLS_CIRCUIT")).expect("the circuit decodes")
}

/// testdata/cells.txtpb's Library on gf180mcuD, of double and unit, and
/// unit's own of its cell.
fn libraries() -> Vec<Library> {
    let mut double = Library::decode_from_slice(&runfile("CELLS")).expect("the cells decode");
    double.pdk = "gf180mcuD".to_string();
    let mut unit = double.clone();
    unit.cells.retain(|c| c.name == "unit");
    unit.top = "unit".to_string();
    vec![double, unit]
}

/// A row of cells of `names`.
fn cells_row(names: &[&str]) -> Native {
    Native::Instances(rows::declarations::Instances {
        left: strings(names),
        right: None,
        name: RowValue::from("stages"),
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: Some("placing.stk:4".to_string()),
    })
}

#[test]
fn a_row_of_cells_is_placed_of_the_cells_given() {
    let declared = declarations(&[cells_row(&["X1", "X3"])]);
    let found = place_with(&placing(), &declared, None, Vec::new(), &libraries())
        .expect("the row of cells is placed");
    let names: Vec<&str> = found.rows[0]
        .contacts
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert!(names.contains(&"stages.X3.y"), "{names:?}");
    assert!(found.shapes.is_empty());
    // Without its cells, it can't be.
    let Err(Failed::Unplaced(found)) = place(&placing(), &declared, None, Vec::new()) else {
        panic!("a row of cells with no cells given is refused");
    };
    let words = found.said();
    assert!(
        words.starts_with(&format!(
            "{BLOCK}: the rows that its stick diagram declares can't be placed:\ntop: \
             placing.stk:4: instances('X1 X3', name='stages'): no cells are given of X1's \
             module, unit"
        )),
        "{words}"
    );
    // And how to give them, as `ChildCells.of_module` says it.
    assert!(
        words.contains("name the block's target in the parent's `children` (ledare_block)"),
        "{words}"
    );
}

#[test]
fn the_rows_are_those_that_the_request_of_their_inputs_places() {
    let package = pair();
    let declared = declarations(&[row("core", &["M0", "M1", "M2"], None), tap("vss")]);
    let found = place(&package, &declared, None, Vec::new()).expect("the rows are placed");
    let request = rows_inputs::request(
        &Pdk::decode_from_slice(&runfile("GF180MCUD")).expect("the descriptor decodes"),
        &declared,
        &package.modules[0],
        &[],
    );
    let Some(place_result::Result::Placed(expected)) = rows::messages::place(&request).result
    else {
        panic!("the request places the rows");
    };
    assert_eq!(Some(&found), expected.rows.as_option());
    assert!(!found.rows.is_empty());
}

#[test]
fn parameters_that_state_single_cuts_are_refused_before_the_rows_are_placed() {
    let stated = parameters("Stated", &[(2, single_cuts(&["d"], Some("w")))]);
    assert_eq!(
        place(&pair(), &Declarations::default(), Some(stated), Vec::new()),
        Err(Failed::Refused(format!(
            "{BLOCK}: its parameters state single cuts (`single_cuts`), but it draws from its \
             stick diagram, which states them itself, their reasons given in its exceptions file \
             (`guideline_decline` for `redundant_cuts`): remove them from its parameters"
        )))
    );
}

#[test]
fn a_statement_that_is_none_is_refused_as_the_rows_can_t_be_placed() {
    let declared = declarations(&[row("core", &["M0"], None), tap("vss")]);
    let Err(Failed::Unplaced(found)) = place(&pair(), &declared, None, vec![Statement::default()])
    else {
        panic!("a statement that is none is refused");
    };
    assert_eq!(
        found.said(),
        format!(
            "{BLOCK}: the rows that its stick diagram declares can't be placed:\n\
             statement: its kind is unset"
        )
    );
}

#[test]
fn the_rows_problems_follow_the_modules_name() {
    let declared = declarations(&[row("core", &["M9"], None), tap("vss")]);
    let Err(Failed::Unplaced(found)) = place(&pair(), &declared, None, Vec::new()) else {
        panic!("a row of a device that the circuit lacks is refused");
    };
    let words = found.said();
    let opening =
        format!("{BLOCK}: the rows that its stick diagram declares can't be placed:\ncell: ");
    assert!(words.starts_with(&opening), "{words}");
    assert!(words.contains("\nRows:\n"), "{words}");
}

#[test]
fn rows_that_mirror_an_undeclared_pair_are_refused_after_the_modules_name() {
    let declared = declarations(&[
        row("core", &["M1"], Some(&["M2"])),
        row("tail", &["M0"], None),
        tap("vss"),
    ]);
    let Err(Failed::Unplaced(found)) = place(&pair(), &declared, None, Vec::new()) else {
        panic!("rows that mirror a pair that the schematic doesn't declare are refused");
    };
    let words = found.said();
    let opening = format!(
        "{BLOCK}: the rows that its stick diagram declares can't be placed:\ncell: the rows \
         mirror M1+M2"
    );
    assert!(words.starts_with(&opening), "{words}");
}

#[test]
fn the_parameters_least_enclosures_are_checked_as_a_layout_states_them() {
    // Of a device that isn't matched: refused before any row is placed, in
    // the words of `Layout.state`'s check, which the Python drawing's `place` raised
    // before its `try`, with no opening of the rows'.
    let unmatched = parameters("Declined", &[(1, declined(&["M0"], "the spec"))]);
    let Err(Failed::Refused(words)) = place(
        &matched(),
        &Declarations::default(),
        Some(unmatched),
        Vec::new(),
    ) else {
        panic!("least enclosures of a device that isn't matched are refused");
    };
    assert_eq!(
        words,
        "cell: no_matched_enclosures(\"M0\", why='the spec'): M0 is no matched \
         transistor or resistor of cell"
    );
    // Of the matched group whole: stated, and so its devices enclosed as
    // any other's.
    let group = parameters("Declined", &[(1, declined(&["M1", "M2"], "the spec"))]);
    let declared = declarations(&[row("core", &["M0", "M1", "M2"], None), tap("vss")]);
    assert!(place(&matched(), &declared, Some(group), Vec::new()).is_ok());
}

#[test]
fn the_diagrams_statements_are_checked_as_a_layout_states_them() {
    // The rows' least poly figures of a net: refused before any row is
    // placed, as the rows that the diagram declares can't be placed.
    let least = Statement {
        kind: Some(statement::Kind::LeastSpaces(Box::new(
            cell_rust_proto::ledare::RelaxationStatement {
                nets: strings(&["tail"]),
                layers: strings(&["poly"]),
                why: "DFM".to_string(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let Err(Failed::Unplaced(found)) = place(&pair(), &Declarations::default(), None, vec![least])
    else {
        panic!("the rows' least figures of a net are refused");
    };
    let words = found.said();
    assert_eq!(
        words,
        format!(
            "{BLOCK}: the rows that its stick diagram declares can't be placed:\ncell: \
             least_spaces(nets=\"tail\", layers=\"poly\", why='DFM'): the rows' poly and \
             diffusion figures are the block's, of no net, and of no metal"
        )
    );
}

/// testdata's latch's and half's Libraries on gf180mcuD.
fn dac_libraries() -> Vec<Library> {
    ["LATCH", "HALF"]
        .into_iter()
        .map(|variable| {
            let mut found =
                Library::decode_from_slice(&runfile(variable)).expect("the cells decode");
            found.pdk = "gf180mcuD".to_string();
            found
        })
        .collect()
}

#[test]
fn rows_of_cells_that_meet_are_placed_edge_to_edge_their_pairs_checked() {
    // testdata/cells_circuit.txtpb's dac: its comparator, XC, over its
    // arrays, XP | XN, a symmetric pair, which the rows mirror.
    let mut package = placing();
    package.top = "dac".to_string();
    let row = |name: &str, left: &[&str], right: Option<&[&str]>, mirrored: &[&str]| {
        Native::Instances(rows::declarations::Instances {
            left: strings(left),
            right: right.map(strings),
            name: RowValue::from(name),
            mirrored: strings(mirrored),
            turned: Vec::new(),
            source: Some("dac.stk:4".to_string()),
        })
    };
    let mut declared = declarations(&[
        row("comparator", &["XC"], None, &[]),
        row("arrays", &["XP"], Some(&["XN"]), &["XP"]),
    ]);
    declared.frames[0].gaps = vec![rows::messages::gap_message(&rows::native::StatedGap::Nm(0))];
    let pins = |row: &str, half: Half, net: &str| Pins {
        row: row.to_string(),
        half,
        net: net.to_string(),
        filter: None,
    };
    declared.meets = [("topp", Half::Left), ("topn", Half::Right)]
        .into_iter()
        .map(|(net, half)| {
            rows::messages::meet_message(&Meet {
                a: pins("comparator", Half::Whole, net),
                b: pins("arrays", half, net),
                source: Some("dac.stk:9".to_string()),
            })
        })
        .collect();
    let found = place_with(&package, &declared, None, Vec::new(), &dac_libraries())
        .expect("the rows are placed");
    let envelope = |k: usize| {
        found.rows[k]
            .envelope
            .as_option()
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(envelope(1).y1, envelope(0).y0);
    // Mirrored without the schematic's pair, the rows are refused.
    let Some(module::Body::Netlist(netlist)) = package
        .modules
        .iter_mut()
        .find(|m| m.name == "dac")
        .and_then(|m| m.body.as_mut())
    else {
        panic!("dac has a netlist");
    };
    netlist.intents.clear();
    let Err(Failed::Unplaced(found)) =
        place_with(&package, &declared, None, Vec::new(), &dac_libraries())
    else {
        panic!("rows that mirror instances that the schematic doesn't pair are refused");
    };
    let words = found.said();
    assert!(words.contains("the rows mirror XN+XP"), "{words}");
}

/// The placement whole of `declarations` of `package`, declared by `form`,
/// at `parameters`, with `statements`, the request carrying no modules, as
/// the drawing step's carries none where no row of cells is declared.
fn placed_as(
    form: Form,
    package: &Package,
    declarations: &Declarations,
    parameters: DynamicMessage,
    statements: Vec<Statement>,
) -> Result<Placement, Failed> {
    placement(
        &Inputs {
            block: BLOCK,
            parameters: &parameters,
            package,
            tech: &tech(),
            declarations,
            statements: &Statements {
                statements,
                ..Default::default()
            },
            part: None,
            form,
        },
        Carried {
            cells: Vec::new(),
            modules: false,
            subcells: Vec::new(),
            child_interfaces: Vec::new(),
        },
    )
}

/// A statement that `devices` keep their layers' least enclosures.
fn enclosures(devices: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::NoMatchedEnclosures(Box::new(
            parameters::NoMatchedEnclosures {
                devices: strings(devices),
                why: Some(why.to_string()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// The statements stated, as their messages.
fn stated_messages(placement: &Placement) -> Vec<Statement> {
    placement
        .stated
        .iter()
        .map(statements::to_message)
        .collect()
}

/// A statement of the rows' least metal widths of `nets`.
fn least_widths(nets: &[&str]) -> Statement {
    Statement {
        kind: Some(statement::Kind::LeastWidths(Box::new(
            cell_rust_proto::ledare::RelaxationStatement {
                nets: strings(nets),
                layers: strings(&["m1"]),
                why: "DFM".to_string(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

#[test]
fn a_diagrams_statements_follow_its_parameters_each_stated_once() {
    // The parameters' least enclosures of M1 and M2, then the diagram's
    // statements, one of them twice: stated once each, in their order, as
    // `Layout.state` keeps them.
    let declared = declarations(&[row("core", &["M0", "M1", "M2"], None), tap("vss")]);
    let group = parameters("Declined", &[(1, declined(&["M1", "M2"], "the spec"))]);
    let found = placed_as(
        Form::Diagram,
        &matched(),
        &declared,
        group,
        vec![
            least_widths(&["tail"]),
            least_widths(&["vb"]),
            least_widths(&["tail"]),
        ],
    )
    .expect("the rows are placed");
    assert_eq!(
        stated_messages(&found),
        vec![
            enclosures(&["M1", "M2"], "the spec"),
            least_widths(&["tail"]),
            least_widths(&["vb"]),
        ]
    );
    // The placement's result whole, which the drawing reads: the rows, the
    // fingers drawn and their description, as the request places them.
    let Some(place_result::Result::Placed(expected)) = rows::messages::place(&found.request).result
    else {
        panic!("the request places the rows");
    };
    assert_eq!(found.placed, *expected);
    assert!(!found.placed.fingers.is_empty());
    assert!(!found.placed.description.is_empty());
    assert!(found.request.modules.is_empty());
}

#[test]
fn a_scripts_statements_are_stated_in_one_call_and_its_parameters_are_the_hosts() {
    // Parameters that state single cuts: the host stated them, so the
    // script's rows aren't refused them, and no least enclosures are stated
    // of its parameters but those that the host wrote.
    let declared = declarations(&[row("core", &["M0", "M1", "M2"], None), tap("vss")]);
    let stated = || parameters("Stated", &[(2, single_cuts(&["d"], Some("w")))]);
    let found = placed_as(
        Form::Script,
        &matched(),
        &declared,
        stated(),
        vec![
            enclosures(&["M1", "M2"], "the spec"),
            least_widths(&["tail"]),
            least_widths(&["tail"]),
        ],
    )
    .expect("the script's rows are placed");
    assert_eq!(
        stated_messages(&found),
        vec![
            enclosures(&["M1", "M2"], "the spec"),
            least_widths(&["tail"])
        ]
    );
    assert!(matches!(
        placed_as(Form::Diagram, &matched(), &declared, stated(), Vec::new()),
        Err(Failed::Refused(words)) if words.contains("its parameters state single cuts")
    ));
    // A refusal names the procedural layout, after its subcell where the
    // rows are a subcell's.
    assert_eq!(
        placed_as(
            Form::Script,
            &matched(),
            &declared,
            stated(),
            vec![Statement::default()]
        )
        .map(|_| ())
        .map_err(|failed| failed.refusal()),
        Err(Some(format!(
            "{BLOCK}: the rows that its procedural layout declares can't be placed:\n\
             statement: its kind is unset"
        )))
    );
    assert_eq!(
        unplaced(Form::Script, BLOCK, Some("core"), "why \n"),
        format!(
            "{BLOCK}: the rows that its procedural layout's subcell core declares can't be \
             placed:\nwhy"
        )
    );
}

#[test]
fn a_placements_failure_of_another_kind_is_raised_as_its_class() {
    // Each kind but a refusal's, as rows/native.py's `_RAISED` raised it,
    // with its words.
    let declarations = Declarations::default();
    for (kind, class) in [
        (Kind::INDEX, "IndexError"),
        (Kind::ASSERTION, "AssertionError"),
        (Kind::OVERFLOW, "OverflowError"),
        (Kind::RUNTIME, "RuntimeError"),
        (Kind::ZERO_DIVISION, "ZeroDivisionError"),
        (Kind::STOP_ITERATION, "StopIteration"),
    ] {
        let problems = message::Problems {
            failure: buffa::MessageField::some(message::Failure {
                kind: kind.into(),
                words: "why".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            failed(Form::Diagram, BLOCK, None, "cell", &problems, &declarations),
            Failed::Raised(class, "why".to_string()),
            "{kind:?}"
        );
    }
    // A refusal's kinds, refused after the module's name where a
    // `RowsError` is.
    for (kind, words) in [
        (Kind::ROWS, "cell: why"),
        (Kind::DECLARATION, "cell: why"),
        (Kind::VALUE, "why"),
    ] {
        let problems = message::Problems {
            failure: buffa::MessageField::some(message::Failure {
                kind: kind.into(),
                words: "why".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            failed(Form::Diagram, BLOCK, None, "cell", &problems, &declarations),
            unplaced_by(Form::Diagram, BLOCK, None, words),
            "{kind:?}"
        );
    }
}

#[test]
fn a_key_errors_words_are_its_keys_repr() {
    // `KeyError(words)`'s `str()`, the words' repr: quoted as Python
    // quotes them, a quote and a backslash escaped, a character that Python
    // prints kept.
    let declarations = Declarations::default();
    for (words, said) in [
        ("x", "'x'"),
        ("it's é", "'it\\'s é'"),
        ("'\"\\\u{7}", "'\\'\"\\\\\\x07'"),
    ] {
        let problems = message::Problems {
            failure: buffa::MessageField::some(message::Failure {
                kind: Kind::KEY.into(),
                words: words.to_string(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            failed(Form::Diagram, BLOCK, None, "cell", &problems, &declarations),
            Failed::Raised("KeyError", said.to_string()),
            "{words}"
        );
    }
}

#[test]
fn a_subcell_of_an_empty_name_is_named_by_none() {
    // As Python's `if subcell` reads "": the rows that its diagram declares.
    assert_eq!(
        unplaced(Form::Diagram, BLOCK, Some(""), "why"),
        unplaced(Form::Diagram, BLOCK, None, "why")
    );
    let declared = declarations(&[row("core", &["M0"], None), tap("vss")]);
    let part = Part::default();
    let parameters = parameters("Pinned", &[]);
    let statements = Statements {
        statements: vec![Statement::default()],
        ..Default::default()
    };
    let tech = tech();
    let inputs = Inputs {
        block: BLOCK,
        parameters: &parameters,
        package: &pair(),
        tech: &tech,
        declarations: &declared,
        statements: &statements,
        part: Some(&part),
        form: Form::Diagram,
    };
    let Err(Failed::Unplaced(found)) = placement(&inputs, Carried::default()) else {
        panic!("a statement of no kind is refused");
    };
    let words = found.said();
    assert_eq!(
        words,
        format!(
            "{BLOCK}: the rows that its stick diagram declares can't be placed:\nstatement: its \
             kind is unset"
        )
    );
}

#[test]
fn the_placement_is_its_reading_then_its_placing() {
    let declared = declarations(&[row("core", &["M0", "M1", "M2"], None), tap("vss")]);
    let parameters = parameters("Pinned", &[]);
    let statements = Statements::default();
    let tech = tech();
    let inputs = Inputs {
        block: BLOCK,
        parameters: &parameters,
        package: &pair(),
        tech: &tech,
        declarations: &declared,
        statements: &statements,
        part: None,
        form: Form::Diagram,
    };
    let read = read(&inputs).expect("the rows are read");
    let placed = crate::place(&inputs, read, Carried::default()).expect("placed");
    let whole = placement(&inputs, Carried::default()).expect("placed");
    assert_eq!(placed.request, whole.request);
    assert_eq!(placed.placed, whole.placed);
}

/// A statement of single cuts of `nets` at `at`.
fn single_at(nets: &[&str], at: &[&str]) -> Statement {
    Statement {
        kind: Some(statement::Kind::SingleCuts(Box::new(
            parameters::SingleCuts {
                nets: strings(nets),
                why: Some("the test's".to_string()),
                at: strings(at),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// The rows of `declarations` of `package` placed with `statements`, as
/// [`place_with`] places them, whole.
fn placed_with(
    package: &Package,
    declarations: &Declarations,
    statements: Vec<Statement>,
) -> Result<Placement, Failed> {
    let parameters = parameters("Pinned", &[]);
    placement(
        &Inputs {
            block: BLOCK,
            parameters: &parameters,
            package,
            tech: &tech(),
            declarations,
            statements: &Statements {
                statements,
                ..Default::default()
            },
            part: None,
            form: Form::Diagram,
        },
        Carried {
            cells: Vec::new(),
            modules: true,
            subcells: Vec::new(),
            child_interfaces: Vec::new(),
        },
    )
}

/// The pair, M1 and M2 a symmetric pair, which its mirrored row mirrors.
fn symmetric() -> Package {
    intended(vec![Intent {
        kind: Some(intent::Kind::from(SymmetryPair {
            a: "M1".to_string(),
            b: "M2".to_string(),
            ..Default::default()
        })),
        ..Default::default()
    }])
}

/// The cuts of `placed`'s rows on `layer` of `net`.
fn cuts_of(placed: &Placement, layer: &str, net: &str) -> usize {
    let none = Rows::default();
    let rows = placed.placed.rows.as_option().unwrap_or(&none);
    rows.shapes
        .iter()
        .filter(|s| s.layer == layer && s.net == net)
        .count()
}

#[test]
fn a_head_that_a_statement_names_by_its_pin_keeps_one_cut() {
    // M0's head on vb, a gate's span that holds one contact on gf180mcuD,
    // draws two, one below the other, by default; named by its pin,
    // `tail.vb.gate.0`, the first of the row's terminals sorted by side, it
    // draws one, recorded by that name, and nothing else changes of the
    // pair's heads. A name that no head has, a routing via's, is left to
    // the lowering.
    let declared = declarations(&[
        row("pair", &["M1"], Some(&["M2"])),
        row("tail", &["M0"], None),
        tap("vss"),
    ]);
    let plain = placed_with(&symmetric(), &declared, Vec::new()).expect("the rows place");
    let stated = placed_with(
        &symmetric(),
        &declared,
        vec![single_at(&["vb"], &["tail.vb.gate.0", "t_vb.vb/x.via"])],
    )
    .expect("the rows place");
    assert_eq!(cuts_of(&plain, "contact", "vb"), 2);
    assert_eq!(cuts_of(&stated, "contact", "vb"), 1);
    for net in ["inp", "inn"] {
        assert_eq!(
            cuts_of(&stated, "contact", net),
            cuts_of(&plain, "contact", net)
        );
    }
    let heads: Vec<(&str, &str, &str)> = (stated.placed.head_cuts.iter())
        .map(|c| {
            let cut = c.cut.as_option().expect("a cut");
            (c.via.as_str(), cut.layer.as_str(), cut.net.as_str())
        })
        .collect();
    assert_eq!(heads, [("tail.vb.gate.0", "contact", "vb")]);
    assert!(stated.placed.head_cuts.iter().all(|c| c.head));
    assert!(plain.placed.head_cuts.is_empty());
}

#[test]
fn a_mirrored_row_s_head_is_named_with_its_image() {
    // The pair's heads, inn's right of the axis and inp's left, each the
    // other's image: one named alone is refused at the row, as a mirrored
    // row's halves are drawn alike; both named draw one cut each.
    let declared = declarations(&[
        row("pair", &["M1"], Some(&["M2"])),
        row("tail", &["M0"], None),
        tap("vss"),
    ]);
    let alone = placed_with(
        &symmetric(),
        &declared,
        vec![single_at(&["inp"], &["pair.inp.gate.1"])],
    );
    let Err(Failed::Unplaced(found)) = alone else {
        panic!("a mirrored row's head named without its image is placed: {alone:?}");
    };
    let words = found.said();
    assert!(
        words.contains(
            "the layout's single cuts name its head pair.inp.gate.1 but not that head's image \
             across the row's axis, pair.inn.gate.0: name it too, as a mirrored row's halves \
             are drawn alike"
        ),
        "{words}"
    );
    let both = placed_with(
        &symmetric(),
        &declared,
        vec![
            single_at(&["inp"], &["pair.inp.gate.1"]),
            single_at(&["inn"], &["pair.inn.gate.0"]),
        ],
    )
    .expect("the rows place");
    let mut named: Vec<&str> = (both.placed.head_cuts.iter())
        .map(|c| c.via.as_str())
        .collect();
    named.sort_unstable();
    named.dedup();
    assert_eq!(named, ["pair.inn.gate.0", "pair.inp.gate.1"]);
    assert_eq!(cuts_of(&both, "contact", "inp"), 1);
    assert_eq!(cuts_of(&both, "contact", "inn"), 1);
}
