use super::*;
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Mosfet, Netlist, Polarity, Port, device, intent,
};
use rows::declarations::{CellRow, Taps, Transistors};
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

/// A `ledare.EdgePin` of port `port` at `um`, a `ledare.Length`'s `um`.
fn pin(port: &str, um: f64) -> Vec<u8> {
    let mut length = vec![0x11];
    length.extend_from_slice(&um.to_le_bytes());
    let mut found = field(1, port.as_bytes());
    found.extend(field(2, &length));
    found
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|i| i.to_string()).collect()
}

#[test]
fn every_flag_is_given_once() {
    let given = |args: &[&str]| flags(args.iter().map(|a| a.to_string()));
    let all: Vec<String> = FLAGS.iter().map(|f| format!("{f}=x")).collect();
    assert!(flags(all.clone()).is_ok());
    assert_eq!(given(&["--block=x"]), Err("--pdk is required".to_string()));
    assert_eq!(
        given(&["--rows=x"]),
        Err("--rows is no flag of place_rows".to_string())
    );
    assert_eq!(
        given(&["--block=x", "--block=y"]),
        Err("--block is given twice".to_string())
    );
    assert_eq!(
        given(&["block"]),
        Err("block: not --flag=value".to_string())
    );
}

#[test]
fn a_refusal_names_the_block_its_process_and_its_diagram() {
    let flags: BTreeMap<String, String> = [
        ("--block", BLOCK),
        ("--pdk", "gf180mcuD"),
        ("--diagram", "ledare/tests/stick_block_test/drawn.stk"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    assert_eq!(
        refusal(&flags, "why"),
        format!(
            "The layout of {BLOCK} on gf180mcuD can't be drawn from its stick diagram, \
             drawn.stk (step rows): nothing that reads the layout can be built until it \
             can.\nwhy"
        )
    );
}

#[test]
fn a_parameters_files_head_names_its_message() {
    let text = "# proto-message: ledare.layout_test.Stated  \n# other\nw { nm: 1 }\n";
    assert_eq!(
        message_of(text, "p.txtpb"),
        Ok("ledare.layout_test.Stated".to_string())
    );
    // Only its head, the lines that start with "#", is read.
    assert_eq!(
        message_of("w { nm: 1 }\n# proto-message: x\n", "p.txtpb"),
        Err("p.txtpb has no `# proto-message:` header".to_string())
    );
}

#[test]
fn parameters_of_two_fields_of_a_statement_are_refused() {
    let twice = parameters(
        "TwiceStated",
        &[
            (1, single_cuts(&["a"], Some("w"))),
            (2, single_cuts(&["b"], Some("w"))),
        ],
    );
    assert_eq!(
        parameters_single_cuts(&twice),
        Err(
            "the parameters have 2 fields of single cuts (first, second): a block states \
             them in one top-level repeated ledare.SingleCuts field"
                .to_string()
        )
    );
    assert_eq!(
        parameters_no_matched_enclosures(&parameters("TwiceDeclined", &[])),
        Err(
            "the parameters have 2 fields of matched devices' least enclosures (first, \
             second): a block states them in one top-level repeated \
             ledare.NoMatchedEnclosures field"
                .to_string()
        )
    );
    assert_eq!(
        stated_pins(&parameters("TwicePinned", &[]), BLOCK),
        Err(format!(
            "{BLOCK}: the parameters have 2 fields of stated pins (first, second): a block \
             states where its pins stand in one top-level repeated ledare.EdgePin field"
        ))
    );
}

#[test]
fn statements_in_no_top_level_repeated_field_are_not_found() {
    let unstated = parameters("Unstated", &[(1, single_cuts(&["a"], Some("w")))]);
    assert_eq!(parameters_single_cuts(&unstated), Ok(Vec::new()));
    assert_eq!(parameters_no_matched_enclosures(&unstated), Ok(Vec::new()));
    assert_eq!(stated_pins(&unstated, BLOCK), Ok(()));
}

#[test]
fn the_parameters_statements_are_written_as_a_layout_writes_them() {
    let stated = parameters("Stated", &[(2, single_cuts(&["s", "d", "s"], Some("w")))]);
    assert_eq!(
        parameters_single_cuts(&stated),
        Ok(vec![Stated::SingleCuts(statements::SingleCuts {
            nets: strings(&["d", "s"]),
            why: "w".to_string(),
            at: Vec::new(),
        })])
    );
    let declined = parameters("Declined", &[(1, declined(&["M2", "M1"], "the spec"))]);
    assert_eq!(
        parameters_no_matched_enclosures(&declined),
        Ok(vec![Stated::NoMatchedEnclosures(
            statements::NoMatchedEnclosures {
                devices: strings(&["M1", "M2"]),
                why: "the spec".to_string(),
            }
        )])
    );
    // Refused as a layout's own statement is, in its words.
    let unreasoned = parameters("Stated", &[(2, single_cuts(&["d"], None))]);
    let written = Stated::SingleCuts(statements::SingleCuts {
        nets: strings(&["d"]),
        why: String::new(),
        at: Vec::new(),
    });
    let wrong = statements::stated_problem(&written).expect("a single cut needs a reason");
    assert_eq!(parameters_single_cuts(&unreasoned), Err(wrong));
}

#[test]
fn a_pins_place_is_a_whole_number_of_nm() {
    let pinned = |um: f64| stated_pins(&parameters("Pinned", &[(1, pin("a", um))]), BLOCK);
    assert_eq!(pinned(1.5), Ok(()));
    assert_eq!(
        pinned(0.0005),
        Err("0.0005 um is not a whole number of nanometers".to_string())
    );
    // In Python's words, its repr of the µm: of two shortest digits that
    // tie, the even.
    assert_eq!(
        pinned(2f64.powi(-25)),
        Err("2.9802322387695312e-08 um is not a whole number of nanometers".to_string())
    );
    // A whole number of nm beyond a 64-bit integer, which Python's ints
    // hold; but not µm whose nm overflow a double, which Python's `round`
    // refused.
    assert_eq!(pinned(1e16), Ok(()));
    assert_eq!(
        pinned(1e306),
        Err("1e+306 um is no length in nanometers: times 1000 it is beyond any double".to_string())
    );
    assert_eq!(
        pinned(f64::NAN),
        Err("cannot convert float NaN to integer".to_string())
    );
    assert_eq!(
        stated_pins(&parameters("Pinned", &[(1, field(2, &[]))]), BLOCK),
        Err("length is unset".to_string())
    );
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
    let parameters = parameters.unwrap_or_else(|| self::parameters("Pinned", &[]));
    let rules = Pdk::decode_from_slice(&runfile("GF180MCUD")).expect("the descriptor decodes");
    placed(&Inputs {
        block: BLOCK,
        parameters: &parameters,
        package,
        rules: &rules,
        declarations,
        statements: &Statements {
            statements,
            ..Default::default()
        },
    })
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
             stick diagram, which states them itself, their reasons given in its BUILD \
             (`guideline_declines`' `redundant_cuts`): remove them from its parameters"
        )))
    );
}

#[test]
fn a_statement_that_is_none_is_refused_as_the_rows_can_t_be_placed() {
    let declared = declarations(&[row("core", &["M0"], None), tap("vss")]);
    assert_eq!(
        place(&pair(), &declared, None, vec![Statement::default()]),
        Err(Failed::Refused(format!(
            "{BLOCK}: the rows that its stick diagram declares can't be placed:\n\
             statement: its kind is unset"
        )))
    );
}

#[test]
fn the_rows_problems_follow_the_modules_name() {
    let declared = declarations(&[row("core", &["M9"], None), tap("vss")]);
    let Err(Failed::Refused(words)) = place(&pair(), &declared, None, Vec::new()) else {
        panic!("a row of a device that the circuit lacks is refused");
    };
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
    let Err(Failed::Refused(words)) = place(&pair(), &declared, None, Vec::new()) else {
        panic!("rows that mirror a pair that the schematic doesn't declare are refused");
    };
    let opening = format!(
        "{BLOCK}: the rows that its stick diagram declares can't be placed:\ncell: the rows \
         mirror (M1, M2)"
    );
    assert!(words.starts_with(&opening), "{words}");
}

#[test]
fn the_parameters_least_enclosures_are_checked_as_a_layout_states_them() {
    // Of a device that isn't matched: refused before any row is placed, in
    // the words of `Layout.state`'s check, which `diagram.place` raised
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
    let Err(Failed::Refused(words)) = place(&pair(), &Declarations::default(), None, vec![least])
    else {
        panic!("the rows' least figures of a net are refused");
    };
    assert_eq!(
        words,
        format!(
            "{BLOCK}: the rows that its stick diagram declares can't be placed:\ncell: \
             least_spaces(nets=\"tail\", layers=\"poly\", why='DFM'): the rows' poly and \
             diffusion figures are the block's, of no net, and of no metal"
        )
    );
}
