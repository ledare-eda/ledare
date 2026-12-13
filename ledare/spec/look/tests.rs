// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The look's program's checks of what reads the block under test: a test's
//! query, against the tests that the pool that it reads runs, and its
//! `where`, matched against the test's conditions as the runner resolves
//! them on a PDK; and the paths inside the block that a look's columns
//! read, walked on its schematic.

use buffa::EnumValue;
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Package, PdkDiode, Port, device, module,
};
use pdk_rust_proto::ledare::{DeviceClass, DiodeClass, Pdk, diode_class};
use quantity_rust_proto::ledare::Quantity;
use spec_format::{Formulas, Inside, read_look, read_spec};

use crate::{Fault, Pool, activities_walked, chosen, walked};

/// A schematic of a stage whose top places an instance, `X1`, of a module
/// of its own: each its nets, its ports and a MOSFET.
fn schematic() -> Package {
    let mosfet = |name: &str, d: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: "vin".to_string(),
            s: "vss".to_string(),
            b: "vss".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let port = |name: &str| Port {
        name: name.to_string(),
        ..Default::default()
    };
    Package {
        top: "stage".to_string(),
        modules: vec![
            Module {
                name: "stage".to_string(),
                ports: vec![port("vin"), port("vout"), port("vss")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["mid", "vin", "vout", "vss"].map(String::from).to_vec(),
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "inner".to_string(),
                        connections: vec![Connection {
                            port: "a".to_string(),
                            net: "vin".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    devices: vec![mosfet("M1", "mid")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "inner".to_string(),
                ports: vec![port("a")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["a", "n1"].map(String::from).to_vec(),
                    devices: vec![mosfet("M2", "n1")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn inside(word: &'static str, path: &str) -> Inside {
    Inside {
        query: "q".to_string(),
        term: format!("{word}(\"DUT/{path}\")"),
        word,
        element: "DUT".to_string(),
        path: path.to_string(),
        at: None,
    }
}

pub(crate) fn messages(faults: Vec<Fault>) -> Vec<String> {
    faults.into_iter().map(|(_, message)| message).collect()
}

#[test]
fn a_path_inside_the_block_is_walked_on_its_schematic() {
    let schematic = schematic();
    let found = [
        inside("v", "mid"),
        inside("v", "X1/n1"),
        inside("v", "M1.g"),
        inside("v", "X1/M2.d"),
        inside("v", "X1.a"),
        inside("i", "M1.d"),
        inside("i", "X1/M2.g"),
    ];
    let strict = |_: &Inside| false;
    assert_eq!(
        messages(walked(&found, &schematic, &pdk(), &strict, &strict).faults),
        Vec::<String>::new()
    );
    let refused = [
        inside("v", "tail"),
        inside("v", "X1/zz"),
        inside("v", "X1/a"),
        inside("v", "M1.b"),
        inside("v", "M1.q"),
        inside("v", "X1.zz"),
        inside("v", "M9.d"),
        inside("i", "M1.q"),
        inside("i", "M9.d"),
        inside("i", "X9/M1.d"),
    ];
    assert_eq!(
        messages(walked(&refused, &schematic, &pdk(), &strict, &strict).faults),
        [
            "v(\"DUT/tail\") names nothing of the block's schematic: probe 'DUT/tail': stage has no instance 'tail' or net 'tail'",
            "v(\"DUT/X1/zz\") names nothing of the block's schematic: probe 'DUT/X1/zz': inner has no instance 'zz' or net 'zz'",
            "v(\"DUT/X1/a\") names nothing of the block's schematic: probe 'DUT/X1/a': 'a' is a port of inner; probe the net that it is connected to",
            "v(\"DUT/M1.b\") is refused: reading 'DUT/M1.b': 'b' is a MOSFET's body, the substrate or a well, which devices share, and no device's own terminal, so no voltage is read at it; its net is read by its name",
            "v(\"DUT/M1.q\") names nothing of the block's schematic: reading 'DUT/M1.q': 'q' isn't a terminal of 'M1', whose terminals are d, g, s",
            "v(\"DUT/X1.zz\") names nothing of the block's schematic: reading 'DUT/X1.zz': 'X1' has no pin 'zz', as inner has no port of the name: its ports are a",
            "v(\"DUT/M9.d\") names nothing of the block's schematic: reading 'DUT/M9.d': stage has no device or instance 'M9'; a voltage is read at a device's terminal or an instance's pin by its path, the instances that hold the part, joined by a slash, and the part's name and the pin's, joined by a dot, as DUT/M1.g or DUT/X1.out",
            "i(\"DUT/M1.q\") names nothing of the block's schematic: M1 has no terminal q: its terminals are d, g, s and b",
            "i(\"DUT/M9.d\") names nothing of the block's schematic: stage has no device M9: its devices are M1",
            "i(\"DUT/X9/M1.d\") names nothing of the block's schematic: stage has no instance X9",
        ]
    );
}

#[test]
fn a_net_that_another_netlist_has_is_left_to_the_tables() {
    // Of a query whose pool reads another netlist than the schematic, an
    // extracted one or one with its children's forms spliced in, a net's
    // path that the schematic lacks is left to the tables, which read that
    // netlist, and so is a pin's form that the schematic names no terminal
    // or pin by, an extracted block's node of that name; a terminal's
    // current is walked still, as it names a schematic device on any
    // netlist, and so is a terminal's voltage, which a body's refuses.
    let schematic = schematic();
    let elsewhere = |_: &Inside| true;
    let found = [
        inside("v", "mid"),
        inside("v", "y.t1"),
        inside("v", "X1/n1.t3"),
        inside("v", "M1.b"),
        inside("i", "M9.d"),
    ];
    let walk = walked(&found, &schematic, &pdk(), &elsewhere, &|_| false);
    assert_eq!(
        messages(walk.faults),
        [
            "v(\"DUT/M1.b\") is refused: reading 'DUT/M1.b': 'b' is a MOSFET's body, the substrate or a well, which devices share, and no device's own terminal, so no voltage is read at it; its net is read by its name",
            "i(\"DUT/M9.d\") names nothing of the block's schematic: stage has no device M9: its devices are M1",
        ]
    );
    assert_eq!(
        messages(walk.left),
        [
            "v(\"DUT/y.t1\") of query q isn't of the block's schematic, and is left to the look's tables, which read the netlist that its pool simulates: probe 'DUT/y.t1': stage has no instance 'y.t1' or net 'y.t1'",
            "v(\"DUT/X1/n1.t3\") of query q isn't of the block's schematic, and is left to the look's tables, which read the netlist that its pool simulates: probe 'DUT/X1/n1.t3': inner has no instance 'n1.t3' or net 'n1.t3'",
        ]
    );
}

/// Of a query of the bias point, whose capture holds the block's nets by
/// their paths in its schematic, after layout too, a path that the schematic
/// lacks is refused, never left to the tables: an extracted block's flat
/// node whose nested path the schematic names, `XX1.n1` of X1's `n1`, with
/// that path to write, and a piece of a wire, of no nested path, in the
/// walk's words alone; the nested path itself is walked. Of a query of
/// another netlist that isn't of the bias point, the flat node is left to
/// the tables, which read it of that netlist.
#[test]
fn a_flat_extracted_node_of_the_bias_point_is_refused_with_its_nested_path() {
    let schematic = schematic();
    let found = [
        inside("v", "XX1.n1"),
        inside("v", "X1/n1"),
        inside("v", "y.t1"),
    ];
    let walk = walked(&found, &schematic, &pdk(), &|_| false, &|_| true);
    let reading = "a voltage is read at a device's terminal or an instance's pin by its path, the instances that hold the part, joined by a slash, and the part's name and the pin's, joined by a dot, as DUT/M1.g or DUT/X1.out";
    assert_eq!(
        messages(walk.faults),
        [
            format!(
                "v(\"DUT/XX1.n1\") names nothing of the block's schematic: reading 'DUT/XX1.n1': stage has no device or instance 'XX1'; {reading}; a query of the bias point reads its capture, which holds the block's nets by their paths in its schematic, after layout too, and this one as DUT/X1/n1: write v(\"DUT/X1/n1\")"
            ),
            format!(
                "v(\"DUT/y.t1\") names nothing of the block's schematic: reading 'DUT/y.t1': stage has no device or instance 'y'; {reading}"
            ),
        ]
    );
    assert!(walk.left.is_empty());
    let left = walked(&found[..1], &schematic, &pdk(), &|_| true, &|_| false);
    assert!(left.faults.is_empty());
    assert_eq!(left.left.len(), 1);
}

/// An activity's tables refuse what its check refuses of its paths, whatever
/// the stored entry publishes, which is both sides of a diode and a port's
/// net: a diode's other side, an N+ diode's anode on the substrate, and a
/// path of the block's own port, `DUT/vss`, which is the fixture's net; and
/// they walk an activity's paths alone, a test's query's being the check's.
#[test]
fn an_activitys_tables_refuse_what_its_check_refuses() {
    let mut schematic = schematic();
    let Some(module::Body::Netlist(stage)) = &mut schematic.modules[0].body else {
        panic!("a netlist");
    };
    stage.devices.push(Device {
        name: "D1".to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            a: "vss".to_string(),
            c: "mid".to_string(),
            cell: "ndiode".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let mut pdk = pdk();
    pdk.diode_classes.push(DiodeClass {
        cell: "ndiode".to_string(),
        junction: EnumValue::Known(diode_class::Junction::N_IN_SUBSTRATE),
        ..Default::default()
    });
    let look = read_look(
        "look(queries = {\"q\": query(activity = \"cycling\"), \"t\": query(test = \"plain\")})\n",
    )
    .expect("the look reads");
    let of = |query: &str, path: &str| Inside {
        query: query.to_string(),
        ..inside("v", path)
    };
    let found = [
        of("q", "D1.c"),
        of("q", "D1.a"),
        of("q", "vss"),
        of("q", "mid"),
        of("t", "tail"),
    ];
    assert_eq!(
        messages(activities_walked(&look, &found, &schematic, &pdk)),
        [
            "v(\"DUT/D1.a\") is refused: reading 'DUT/D1.a': 'a' is an N+ diode's anode, the substrate, which devices share, and no device's own terminal, so no voltage is read at it; its net is read by its name",
            "v(\"DUT/vss\") names nothing of the block's schematic: probe 'DUT/vss': 'vss' is a port of stage; probe the net that it is connected to",
        ]
    );
}

/// A PDK whose core devices' nominal supply is 1.8 V, which caps no supply.
pub(crate) fn pdk() -> Pdk {
    Pdk {
        name: "test".to_string(),
        device_classes: vec![DeviceClass {
            name: "core".to_string(),
            nominal_supply: Quantity {
                value: Some(1.8),
                unit: Some("V".to_string()),
                ..Default::default()
            }
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

const SPEC: &str = r#"pvt = corners("tt", "ss") * temperatures(27, 125)

spec(
    no_dc_state = "a fixture",
    no_activity = "a fixture",
    tests = {
        "corners": test(
            conditions = pvt,
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "plain": test(expect = [at_least(condition().vdd, q("0 V"), label = "vdd")]),
        "swept": test(
            conditions = sweep("vcm", q("0.4 V"), q("0.6 V")),
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "narrowed": test(
            conditions = pvt,
            after_layout = after_layout(
                conditions = corners("tt") * temperatures(27),
                why = "the corners after layout at room temperature alone",
            ),
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "extremes": test(
            conditions = corners("tt", "ss") * temperatures(-40, 125),
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "area": test(expect = [at_most(layout().area, q("100 um^2"), label = "area")]),
        "offset": test(
            measures = [offsets := monte_carlo(bench().offset, samples = 5)],
            expect = [at_most(sigma(offsets.offset), q("1 mV"), label = "offset")],
        ),
    },
)
"#;

/// The faults of each query of a test, `test`, at `where`, a look's before
/// layout.
fn chosen_of(test: &str, written: &str) -> Vec<String> {
    chosen_after(test, written, false)
}

/// The faults of each query of a test, `test`, at `where`, a look's, after
/// layout where `extracted`, of a pool that runs each test.
fn chosen_after(test: &str, written: &str, extracted: bool) -> Vec<String> {
    chosen_in(test, Some(written), extracted, &Pool::default())
}

/// The faults of a query of a test, `test`, at `where` where it is given,
/// a look's, after layout where `extracted`, that reads `pool`.
fn chosen_in(test: &str, written: Option<&str>, extracted: bool, pool: &Pool) -> Vec<String> {
    chosen_with("", test, written, extracted, pool)
}

/// The faults of a query of a test, `test`, at `where` where it is given,
/// a look's whose formulas are `bound`, after layout where `extracted`,
/// that reads `pool`.
fn chosen_with(
    bound: &str,
    test: &str,
    written: Option<&str>,
    extracted: bool,
    pool: &Pool,
) -> Vec<String> {
    let spec = read_spec(SPEC).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let at = written.map_or(String::new(), |written| format!(", where = {written}"));
    let look = read_look(&format!(
        "{bound}look(queries = {{\"q\": query(test = \"{test}\"{at})}})\n"
    ))
    .expect("the look reads");
    messages(chosen(
        &look,
        &spec,
        &formulas,
        "spec",
        &pdk(),
        extracted,
        pool,
    ))
}

#[test]
fn a_tests_query_chooses_among_the_calls_that_its_conditions_resolve_to() {
    assert_eq!(
        chosen_of("corners", "corners(\"ss\") * temperatures(125)"),
        Vec::<String>::new()
    );
    // Of the axes that where names alone.
    assert_eq!(
        chosen_of("corners", "corners(\"ss\")"),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_of("corners", "temperatures(27, 85)"),
        [
            "query q's where chooses 85 degC, at which test corners has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
    assert_eq!(
        chosen_of("corners", "corners(\"ss\") * supplies(1.1)"),
        [
            "query q's where chooses by supply, which test corners's conditions don't state, as where is matched against them: they state corner and temperature"
        ]
    );
    // A test of no conditions runs at one condition, the nominal one, which
    // any where misses, however many calls its populations give it there.
    assert_eq!(
        chosen_of("plain", "corners(\"tt\")"),
        [
            "query q's where chooses by corner, which test plain's conditions don't state, as where is matched against them: they state none, and it runs at one condition, the nominal one, which no where matches"
        ]
    );
    // An axis of the block's own, of a value in another unit.
    assert_eq!(
        chosen_of("swept", "sweep(\"vcm\", q(\"600 mV\"))"),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_of("swept", "sweep(\"vcm\", q(\"0.5 V\"))"),
        [
            "query q's where chooses vcm 0.5 V, at which test swept has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
}

#[test]
fn each_branch_of_a_sum_chooses_by_the_axes_that_it_names() {
    // A test that runs at -40 and 125 degC alone, as the buffer's static
    // levels' test does: each branch of a sum is matched on its own axes,
    // so that the corner's branch reads no temperature, as the nominal
    // 27 degC that it resolves to, which no call runs at.
    let every = Pool::default();
    for written in [
        "corners(\"ss\")",
        "temperatures(125)",
        "corners(\"ss\") + temperatures(125)",
        "temperatures(125) + corners(\"ss\") * temperatures(-40)",
    ] {
        assert_eq!(
            chosen_in("extremes", Some(written), false, &every),
            Vec::<String>::new(),
            "{written}"
        );
    }
    // A branch that matches no call is refused, on its own axes.
    assert_eq!(
        chosen_in(
            "extremes",
            Some("corners(\"ff\") + temperatures(125)"),
            false,
            &every
        ),
        [
            "query q's where chooses corner ff, at which test extremes has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
    assert_eq!(
        chosen_in(
            "extremes",
            Some("corners(\"ss\") + temperatures(27)"),
            false,
            &every
        ),
        [
            "query q's where chooses 27 degC, at which test extremes has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
    // A formula that adds products, a factor of a product, is distributed
    // over the product's other factors: each branch names a corner and a
    // temperature.
    let either = "either = corners(\"ss\") + corners(\"tt\")\n\n";
    assert_eq!(
        chosen_with(
            either,
            "extremes",
            Some("temperatures(-40) * either"),
            false,
            &every
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_with(
            either,
            "extremes",
            Some("temperatures(27) * either"),
            false,
            &every
        ),
        [
            "query q's where chooses corner ss, 27 degC, at which test extremes has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling",
            "query q's where chooses corner tt, 27 degC, at which test extremes has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling",
        ]
    );
}

#[test]
fn a_tests_query_after_layout_chooses_among_the_calls_that_its_check_after_layout_runs() {
    // Before layout, each of the test's conditions; after layout, the subset
    // that its after_layout runs, tt at 27 degC alone.
    assert_eq!(
        chosen_after("narrowed", "corners(\"tt\") * temperatures(125)", false),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_after("narrowed", "corners(\"tt\") * temperatures(125)", true),
        [
            "query q's where chooses corner tt, 125 degC, at which test narrowed runs no call after layout: its after_layout narrows its conditions there, to corner tt, 27 degC"
        ]
    );
    assert_eq!(
        chosen_after("narrowed", "corners(\"tt\") * temperatures(27)", true),
        Vec::<String>::new()
    );
    // A test that no after_layout narrows runs each condition after layout.
    assert_eq!(
        chosen_after("corners", "corners(\"ss\") * temperatures(125)", true),
        Vec::<String>::new()
    );
}

#[test]
fn a_tests_query_reads_a_test_that_its_pool_runs() {
    let every = Pool::default();
    for test in ["corners", "area", "offset"] {
        assert_eq!(chosen_in(test, None, false, &every), Vec::<String>::new());
    }
    // A pool whose target's tests name some alone, a sweep's variant's,
    // plans those alone, so that a query of another is refused, with a where
    // or without one.
    let some = Pool {
        tests: vec!["test_plain".to_string(), "test_swept".to_string()],
        ..Pool::default()
    };
    assert_eq!(chosen_in("plain", None, false, &some), Vec::<String>::new());
    let unplanned = [
        "query q reads test corners, which the block's pool doesn't plan: its target's tests name plain and swept alone",
    ];
    assert_eq!(chosen_in("corners", None, false, &some), unplanned);
    assert_eq!(
        chosen_in("corners", Some("corners(\"ss\")"), false, &some),
        unplanned
    );
    // Before layout, a block's pool leaves a test that needs the drawn
    // layout to its check after layout, where the block has one, and to no
    // check, where it has none.
    let before = Pool {
        defers_layout: true,
        layout: true,
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("area", None, false, &before),
        [
            "query q reads test area, which the block's pool before layout leaves to its check after layout, as it reads the drawn cell's size, layout().area or layout().width: read it after layout, with postlayout = True"
        ]
    );
    assert_eq!(
        chosen_in("corners", None, false, &before),
        Vec::<String>::new()
    );
    let layoutless = Pool {
        defers_layout: true,
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("area", None, false, &layoutless),
        [
            "query q reads test area, which no check of the block runs, as it reads the drawn cell's size, layout().area or layout().width, and it has no layout to draw"
        ]
    );
    // A test that measures a simulation that the block's unsimulated leaves
    // out no check runs.
    let unsimulated = Pool {
        unsimulated: vec!["monte_carlo".to_string()],
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("offset", None, false, &unsimulated),
        [
            "query q reads test offset, which the block's checks don't run, as it measures monte_carlo, which the block's unsimulated leaves out"
        ]
    );
    // A selection that the runner refuses the check refuses too.
    let unknown = Pool {
        tests: vec!["test_nothing".to_string()],
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("plain", None, false, &unknown),
        [
            "the block's pool names tests that its spec lacks, test_nothing: its tests are test_corners, test_plain, test_swept, test_narrowed, test_extremes, test_area, test_offset"
        ]
    );
    let leaves_none = Pool {
        tests: vec!["test_plain".to_string()],
        unsimulated: vec!["monte_carlo".to_string()],
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("plain", None, false, &leaves_none),
        [
            "unsimulated names monte_carlo, but the spec has no test that measures monte_carlo(bench().<instance>, samples = n): remove it"
        ]
    );
}
