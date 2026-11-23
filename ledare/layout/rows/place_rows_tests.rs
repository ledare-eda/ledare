use super::*;
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Mosfet, Netlist, Polarity, Port, SymmetryPair, device, intent,
    module,
};
use parameters_rust_proto::ledare as parameters;
use part_rust_proto::ledare::stick::Part;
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
fn the_childrens_cells_are_given_once_each_in_order() {
    let mut args: Vec<String> = FLAGS.iter().map(|f| format!("{f}=x")).collect();
    let leaf = flags(args.clone()).expect("a leaf's flags");
    assert!(leaf.cells.is_empty());
    args.insert(2, "--cells=a.binpb".to_string());
    args.push("--cells=b.binpb".to_string());
    let parent = flags(args).expect("a parent's flags");
    assert_eq!(parent.cells, strings(&["a.binpb", "b.binpb"]));
    assert!(!parent.flags.contains_key("--cells"));
}

#[test]
fn a_subcells_callees_are_given_a_part_and_cells_each_with_its_part_alone() {
    // A subcell that calls subcells of its own is given each, its part and
    // its cells, in the order given; the block's subcells come by their
    // directory, which a subcell's part, given its callees apart, is never
    // given with; and a callee without its part, or given to no subcell, is
    // refused.
    let args: Vec<String> = FLAGS.iter().map(|f| format!("{f}=x")).collect();
    let with = |extra: &[&str]| {
        let mut all = args.clone();
        all.extend(extra.iter().map(|a| a.to_string()));
        flags(all)
    };
    let found = with(&[
        "--part=outer.binpb",
        "--callee=b/part.binpb|b/cells.binpb",
        "--callee=a/part.binpb|a/cells.binpb",
    ])
    .expect("a nesting subcell's flags");
    assert_eq!(
        found.callees,
        [
            ("b/part.binpb".to_string(), "b/cells.binpb".to_string()),
            ("a/part.binpb".to_string(), "a/cells.binpb".to_string()),
        ]
    );
    assert!(!found.flags.contains_key("--callee"));
    assert_eq!(
        with(&["--callee=a/part.binpb|a/cells.binpb"]),
        Err(
            "--callee without --part: a callee's part and cells are given to the subcell that \
             calls it"
                .to_string()
        )
    );
    assert_eq!(
        with(&["--part=outer.binpb", "--callee=a/part.binpb"]),
        Err(
            "--callee=a/part.binpb: give a callee's part and its cells, --callee=<part>|<cells>"
                .to_string()
        )
    );
    assert!(
        with(&["--part=outer.binpb", "--subcells=d", "--subcell-cells=c"])
            .unwrap_err()
            .starts_with("--part and --subcells:")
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
        refusal(&flags, None, "why"),
        format!(
            "The layout of {BLOCK} on gf180mcuD can't be drawn from its stick diagram, \
             drawn.stk (step rows): nothing that reads the layout can be built until it \
             can.\nwhy"
        )
    );
    // A subcell's rows, by its def's name, never the diagram's file, whose
    // lines its declarations' sources aren't; and so the rows that it
    // can't place, as the drawing step says them (`DiagramError`).
    assert_eq!(
        refusal(&flags, Some("ringed"), "why"),
        format!(
            "The layout of {BLOCK} on gf180mcuD can't be drawn from its stick diagram's \
             subcell ringed (step rows): nothing that reads the layout can be built until \
             it can.\nwhy"
        )
    );
    assert_eq!(
        unplaced(BLOCK, Some("ringed"), "why\n"),
        format!(
            "{BLOCK}: the rows that its stick diagram's subcell ringed declares can't be placed:\nwhy"
        )
    );
    assert_eq!(
        unplaced(BLOCK, None, "why"),
        format!("{BLOCK}: the rows that its stick diagram declares can't be placed:\nwhy")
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
    let rules = Pdk::decode_from_slice(&runfile("GF180MCUD")).expect("the descriptor decodes");
    placement(&Inputs {
        block: BLOCK,
        parameters: &parameters,
        package,
        rules: &rules,
        declarations,
        statements: &Statements::default(),
        cells: &[],
        part,
        subcells: &[],
    })
    .map(|(_, rows)| rows)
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
        Err(Failed::Refused(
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
    let Err(Failed::Refused(words)) =
        place_of(&package, &declared, parameters("Pinned", &[]), Some(&part))
    else {
        panic!("a subcell's rows that mirror a pair to the wrong image are placed");
    };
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
    let rules = Pdk::decode_from_slice(&runfile("GF180MCUD")).expect("the descriptor decodes");
    placement(&Inputs {
        block: BLOCK,
        parameters: &parameters,
        package,
        rules: &rules,
        declarations,
        statements: &Statements {
            statements,
            ..Default::default()
        },
        cells,
        part: None,
        subcells: &[],
    })
    .map(|(_, rows)| rows)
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
    let Err(Failed::Refused(words)) = place(&placing(), &declared, None, Vec::new()) else {
        panic!("a row of cells with no cells given is refused");
    };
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
    let Err(Failed::Refused(words)) =
        place_with(&package, &declared, None, Vec::new(), &dac_libraries())
    else {
        panic!("rows that mirror instances that the schematic doesn't pair are refused");
    };
    assert!(words.contains("the rows mirror (XN, XP)"), "{words}");
}
