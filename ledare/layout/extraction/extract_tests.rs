//! The extraction's steps held to extraction.py's, floating.py's and
//! eda.py's on texts of Magic's files, each answer worked from the Python.

use std::collections::HashSet;

use external_spice::{Card as Parsed, Item, Spice, Vocabulary};
use pdk_rust_proto::ledare::{CapacitorClass, DiodeClass, DiodeSpice, Pdk, SpiceGeometry};

use crate::extract::{in_netlist_units, stated_exclusions};
use crate::{floating, marks, named, readers};

/// The netlist of `cards`, a subcircuit `top` of `pins`, as the grammar
/// parses Magic's, its names made up.
fn spice(pins: &str, cards: &[&str]) -> Spice {
    let text = format!(".subckt top {pins}\n{}\n.ends\n", cards.join("\n"));
    let cell = |name: &str, parameters: &[&str]| {
        (
            name.to_string(),
            parameters.iter().map(|p| p.to_string()).collect(),
        )
    };
    let vocabulary = Vocabulary {
        subcircuits: [
            cell("nfet", &["w"]),
            cell("cap_x", &["w", "l"]),
            cell("dio", &["area", "pj"]),
        ]
        .into(),
        models: Default::default(),
    };
    external_spice::parse("top", &text, &vocabulary, true).expect("a netlist")
}

/// Each card's words, joined.
fn texts(spice: &Spice) -> Vec<String> {
    spice.cards().map(Parsed::text).collect()
}

#[test]
fn words_and_quotes_are_python_s() {
    assert_eq!(
        readers::words("  device  mosfet\tnfet 1 2 "),
        ["device", "mosfet", "nfet", "1", "2"]
    );
    assert_eq!(readers::quoted(r#"a "b#" c "" "d" "e"#), ["b#", "", "d"]);
    assert_eq!(readers::bare("a_1_2##"), "a_1_2");
    // Python's round: a half to the even.
    assert_eq!(readers::round(2.5), Ok(2));
    assert_eq!(readers::round(-3.5), Ok(-4));
    assert_eq!(readers::round(f64::NAN).unwrap_err().class, "ValueError");
    assert_eq!(
        readers::float("x").unwrap_err(),
        net_names::Raised::new("ValueError", "could not convert string to float: 'x'")
    );
}

#[test]
fn a_transistor_s_point_is_its_device_s_on_its_nodes() {
    // Two in parallel on one gate, paired in the order of their names and
    // points; one of another model, and a device of three terminals, left
    // out.
    let res_ext = "\
device mosfet nfet 20 10 4 2 \"vss\" \"g#\" \"a\" \"b\" 1
device mosfet nfet 10 30 4 2 \"vss\" \"g\" \"b\" \"a\" 1
device mosfet pfet 0 0 4 2 \"vdd\" \"g\" \"a\" \"b\" 1
device mosfet nfet 5 5 4 2 \"vss\" \"g\" \"a\" 1
";
    let netlist = spice(
        "a b",
        &[
            "XM2 a g b vss nfet w=1",
            "XM1 b g a vss nfet w=1",
            "R1 a b 5",
        ],
    );
    let found = readers::points(&netlist, res_ext, 0.5).expect("points");
    // 0.5 um a unit: (10, 30) is (5000, 15000) nm.
    assert_eq!(
        found,
        [
            ("XM1".to_string(), 5000, 15000),
            ("XM2".to_string(), 10000, 5000)
        ]
    );
}

fn pdk() -> Pdk {
    let mut pdk = Pdk::default();
    pdk.simulation.get_or_insert_default().length_unit_m = 1e-6;
    pdk.capacitor_classes.push(CapacitorClass {
        cell: "cap_mim".into(),
        extracted_cell: "cap_x".into(),
        spice: SpiceGeometry {
            width: "w".into(),
            length: "l".into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    });
    pdk.diode_classes.push(DiodeClass {
        cell: "dio".into(),
        spice: DiodeSpice {
            area: "area".into(),
            perimeter: "pj".into(),
            extracted_area_factor: 4,
            extracted_perimeter_factor: 1,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    });
    pdk
}

#[test]
fn a_plate_is_its_device_s_of_its_nodes_and_size() {
    let ext = "\
device subckt cap_x 2 4 10 20 w=6 l=8 \"sub\" \"a\" 1 \"b\" 1
device subckt cap_x 40 4 10 20 w=6 l=8 \"sub\" \"a\" 1 \"b\" 1
";
    let res_ext = "\
device subckt cap_x 40 4 10 20 \"sub\" \"a\" 1 \"b#\" 1
device subckt cap_x 2 4 10 20 \"sub\" \"a\" 1 \"b\" 1
";
    // Of 3 um by 4 um, at 0.5 um a unit; C2 of none of the size.
    let netlist = spice(
        "a b",
        &[
            "XC2 a b cap_x w=3 l=5",
            "XC1 a b cap_x w=3 l=4",
            "XC0 a b cap_x w=3 l=4",
        ],
    );
    let found = readers::plate_points(&netlist, ext, res_ext, 0.5, &pdk()).expect("plates");
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort();
    assert_eq!(
        found,
        [
            ("XC0".to_string(), (1000, 2000)),
            ("XC1".to_string(), (20000, 2000))
        ]
    );
    // Where a plate stands turned, the capacitor of none is refused.
    let turned = [(0, 0, 1, 1)];
    let refused = readers::check_plates(&netlist, &found.into_iter().collect(), &turned, &pdk())
        .expect("read");
    assert!(refused.is_some_and(|words| words.contains("MIM capacitors XC2, so not")));
}

#[test]
fn the_substrate_and_the_nodes_are_python_s() {
    let ext = "\
substrate \"vss#\" 0 0 p 0 0
node \"a\" 1 2 10 20 m1 0 0
node \"b_1_2#\" 1 2 30 40 m2 0 0
";
    assert_eq!(
        readers::substrates(ext).into_iter().collect::<Vec<_>>(),
        ["vss", "vss#"]
    );
    let found = readers::nodes(ext).expect("nodes");
    assert_eq!(found[1].0, "b_1_2");
    assert_eq!(found[1].1, ["30", "40", "m2"].map(String::from));
    assert_eq!(
        readers::nodes("node \"a\" 1 2").unwrap_err().class,
        "IndexError"
    );
}

#[test]
fn a_floating_node_is_taken_out_exactly() {
    // f floats between a and b, g between b and the kept substrate: f's
    // 2fF and 3fF add 1.2fF to a and b's 1fF; g's to b and vss a new card.
    let netlist = spice(
        "a b",
        &[
            "XM1 a b b vss nfet",
            "C1 a b 1f",
            "C2 a f 2f",
            "C3 f b 3f",
            "C4 b g 1f",
            "C5 g vss 1f",
            "C6 a a 1f",
        ],
    );
    let kept: HashSet<String> = ["vss".to_string()].into();
    let (found, taken) = floating::eliminate(&netlist, &kept).expect("eliminated");
    assert_eq!(taken, floating::Taken { nodes: 2, pairs: 2 });
    assert_eq!(
        texts(&found),
        [
            "XM1 a b b vss nfet",
            // 1e-15 + 2e-15 * 3e-15 / 5e-15, written to nine digits.
            "C1 a b 2.2f",
            "C6 a a 1f",
            "Cf0 b vss 0.5f",
        ]
    );
    // None floats: the netlist as it was.
    let (same, none) = floating::eliminate(&spice("a b", &["C1 a b 1f"]), &kept).expect("read");
    assert_eq!(
        (texts(&same), none.nodes),
        (vec!["C1 a b 1f".to_string()], 0)
    );
    // A capacitor of one node, as an edit leaves one that the grammar
    // refused, as Python's unpacking refused it.
    let mut edited = spice("a b", &["C1 a b 1f"]);
    if let Some(Item::Card(card)) = edited.body.first_mut() {
        card.words = ["C1", "a", "1f"].map(String::from).to_vec();
    }
    assert_eq!(
        floating::eliminate(&edited, &kept).unwrap_err().class,
        "ValueError"
    );
}

#[test]
fn a_coupling_too_small_to_tell_is_written_zero() {
    // 1e-12 fF through a floating node, under 1e-21 F.
    let netlist = spice(
        "a b",
        &["XM1 a b b b nfet", "C1 a f 1e-12f", "C2 f b 1e-12f"],
    );
    let (found, _) = floating::eliminate(&netlist, &HashSet::new()).expect("eliminated");
    assert_eq!(texts(&found), ["XM1 a b b b nfet", "Cf0 a b 0"]);
}

#[test]
fn the_nets_are_named_by_their_places() {
    // Magic's a_1_2 is at the place where the labelled extraction has out;
    // mid's network replaced its node, whose largest node gets its name.
    let ext = "\
node \"a_1_2#\" 1 2 10 20 m1 0 0
node \"mid\" 1 2 30 40 m1 0 0
";
    let named_ext = "\
node \"out\" 1 2 10 20 m1 0 0
node \"inner\" 1 2 30 40 m1 0 0
";
    let netlist = spice(
        "a_1_2#",
        &[
            "R1 mid.n1 mid.n2 5",
            "XM1 a_1_2# mid.n1 a_1_2# a_1_2# nfet",
            "C1 mid.n2 a_1_2# 2f",
            "C2 mid.n1 a_1_2# 1f",
        ],
    );
    let found = named::named_nets(&netlist, ext, named_ext).expect("named");
    assert_eq!(found.pins, ["out"]);
    assert_eq!(
        texts(&found),
        [
            "R1 inner.n1 inner 5",
            "XM1 out inner.n1 out out nfet",
            "C1 inner out 2f",
            "C2 inner.n1 out 1f",
        ]
    );
    let missing = named::named_nets(&netlist, ext, "node \"out\" 1 2 10 20 m1 0 0\n");
    assert_eq!(
        missing.unwrap_err().words,
        "net mid is not in the extraction with labels"
    );
    let twice = named::named_nets(
        &netlist,
        ext,
        "node \"out\" 1 2 10 20 m1 0 0\nnode \"in\" 1 2 10 20 m1 0 0\n",
    );
    assert_eq!(twice.unwrap_err().words, "nets out and in are at one place");
}

#[test]
fn a_diode_s_area_is_in_the_netlists_units() {
    let netlist = spice(
        "a b",
        &[
            "XD1 a b dio area=1e-12 pj=4e-06",
            "XD2 a b dio area=1e-12",
            "XM1 a b b b nfet",
        ],
    );
    let found = in_netlist_units(&netlist, &pdk()).expect("divided");
    assert_eq!(
        texts(&found),
        [
            // Divided by its factor, written as Python's repr writes it; the
            // perimeter's factor of 1 too.
            "XD1 a b dio area=2.5e-13 pj=4e-06",
            "XD2 a b dio area=1e-12",
            "XM1 a b b b nfet",
        ]
    );
}

#[test]
fn a_comment_between_cards_stays_where_it_is() {
    let netlist = spice(
        "a b",
        &["C1 a f 1f", "* between", "C2 f b 1f", "XM1 a b b b nfet"],
    );
    let (found, _) = floating::eliminate(&netlist, &HashSet::new()).expect("eliminated");
    let items: Vec<String> = (found.body.iter())
        .map(|item| match item {
            Item::Card(card) => card.text(),
            Item::Comment(text) => text.clone(),
        })
        .collect();
    assert_eq!(items, ["* between", "XM1 a b b b nfet", "Cf0 a b 0.5f"]);
}

#[test]
fn a_new_coupling_follows_the_last_capacitor_and_the_substrate_stays() {
    // f floats between a and the substrate, which only capacitors touch
    // and which is kept: a coupling of a to it is added after C3, the last
    // capacitor, before the cards after it.
    let netlist = spice(
        "a b",
        &["C1 a f 2f", "C2 f vss 2f", "C3 a b 1f", "XM1 a b b b nfet"],
    );
    let kept: HashSet<String> = ["vss".to_string()].into();
    let (found, taken) = floating::eliminate(&netlist, &kept).expect("eliminated");
    assert_eq!(taken, floating::Taken { nodes: 1, pairs: 1 });
    assert_eq!(
        texts(&found),
        ["C3 a b 1f", "Cf0 a vss 1f", "XM1 a b b b nfet"]
    );
}

#[test]
fn a_naming_problem_is_a_mark_a_line() {
    assert_eq!(
        marks::unnamed_lines("the netlist doesn't name:\nX1 is no device\r\nX2 neither"),
        "* ledare: not named as the schematic: the netlist doesn't name:\n\
         * ledare: not named as the schematic: X1 is no device\n\
         * ledare: not named as the schematic: X2 neither\n"
    );
    assert_eq!(
        marks::own_fill_line(3, 2, &["m3".to_string(), "m4".to_string()]),
        "* ledare: own fill 3 squares, 2 stated exclusions, open m3 m4\n"
    );
}

/// A structure of `elements`, of the dates that gdstk writes.
fn structure(name: &str, elements: Vec<gds::Element>) -> gds::Structure {
    gds::Structure {
        name: name.to_string(),
        dates: gdstk_held::DATES,
        class: None,
        elements,
    }
}

fn element(kind: gds::ElementKind) -> gds::Element {
    gds::Element {
        kind,
        flags: None,
        plex: None,
        properties: Vec::new(),
    }
}

fn square(layer: u16, datatype: u16) -> gds::Element {
    let points = [(0, 0), (1, 0), (1, 1), (0, 1), (0, 0)];
    element(gds::ElementKind::Boundary(gds::Boundary {
        layer,
        datatype,
        points: points.iter().map(|&(x, y)| gds::Point { x, y }).collect(),
    }))
}

fn reference(cell: &str, array: Option<gds::Array>) -> gds::Element {
    element(gds::ElementKind::Reference(gds::Reference {
        structure: cell.to_string(),
        transform: None,
        origin: gds::Point { x: 0, y: 0 },
        array,
    }))
}

#[test]
fn the_stated_exclusions_are_counted_where_they_land() {
    use pdk_rust_proto::ledare::{FillLayer, FillMark, GdsLayer, Layer};
    let gds_layer = |layer: i32, datatype: i32| GdsLayer {
        layer,
        datatype,
        ..Default::default()
    };
    let mut pdk = Pdk::default();
    let layout = pdk.layout.get_or_insert_default();
    layout.stated_fill_exclusions = vec!["dnwell".into(), "other".into()];
    layout.layers.push(Layer {
        name: "dnwell".into(),
        gds: gds_layer(12, 0).into(),
        ..Default::default()
    });
    let fill = pdk
        .verification
        .get_or_insert_default()
        .fill
        .get_or_insert_default();
    for (layer, mark) in [("m1", 34), ("m2", 36)] {
        fill.layers.push(FillLayer {
            layer: layer.into(),
            ..Default::default()
        });
        fill.marks.push(FillMark {
            gds: gds_layer(mark, 5).into(),
            keeps: vec![layer.into()],
            ..Default::default()
        });
    }
    // The top places mid twice and as an array, each a reference once;
    // mid places leaf; a fill cell's exclusions aren't counted.
    let array = gds::Array {
        columns: 3,
        rows: 1,
        columns_end: gds::Point { x: 3, y: 0 },
        rows_end: gds::Point { x: 0, y: 1 },
    };
    let library = gds::Library {
        version: 600,
        dates: gdstk_held::DATES,
        name: "library".into(),
        options: Vec::new(),
        units: gds::Units {
            user_units_per_database_unit: gdstk_held::real_of(1e-3).expect("a real"),
            metres_per_database_unit: gdstk_held::real_of(1e-9).expect("a real"),
        },
        structures: vec![
            structure(
                "top",
                vec![
                    reference("mid", None),
                    reference("mid", None),
                    reference("mid", Some(array)),
                    reference("top_fill", None),
                ],
            ),
            structure(
                "mid",
                vec![
                    square(12, 0),
                    reference("leaf", None),
                    reference("mid_fill", None),
                ],
            ),
            structure("leaf", vec![square(12, 0), square(12, 1)]),
            structure("mid_fill", vec![square(12, 0)]),
            structure("top_fill", vec![square(34, 5)]),
        ],
    };
    let bytes = library.write().expect("a GDS's bytes");
    let (count, opened) = stated_exclusions(&bytes, &pdk).expect("counted");
    // mid's own 3 times, leaf's under each of them.
    assert_eq!(count, 6);
    // m2's mark isn't over the top cell, m1's is.
    assert_eq!(opened, ["m2"]);
}

#[test]
fn a_sum_is_python_s_compensated_sum() {
    // CPython 3.12's sum([0.1, 0.2, 0.3]) is 0.6, where adding them in turn
    // gives 0.6000000000000001.
    assert_eq!(floating::python_sum([0.1, 0.2, 0.3].into_iter()), 0.6);
    assert_eq!(
        floating::python_sum([-0.0].into_iter()).to_bits(),
        0.0f64.to_bits()
    );
    assert_eq!(floating::python_sum(std::iter::empty()), 0.0);
    // A compensation past a double's range isn't added.
    assert_eq!(
        floating::python_sum([f64::MAX, f64::MAX, -f64::MAX].into_iter()),
        f64::INFINITY
    );
}

#[test]
fn a_floating_node_s_total_is_python_s_sum_in_magic_s_order() {
    // !1502's review: four couplings in Magic's order, whose total that
    // adds them in turn writes 0.0107304687f of a and c.
    let netlist = spice(
        "a b c d",
        &[
            "C0 f d 0.01f",
            "C1 f c 0.067f",
            "C2 f b 0.138f",
            "C3 f a 0.041f",
        ],
    );
    let (found, _) = floating::eliminate(&netlist, &HashSet::new()).expect("eliminated");
    let texts = texts(&found);
    assert!(
        texts.contains(&"Cf1 a c 0.0107304688f".to_string()),
        "{texts:?}"
    );
}

/// The fixtures' cells: a MOSFET, a capacitor, a resistor and a diode.
fn cells() -> readers::DeviceCells<'static> {
    readers::DeviceCells {
        mosfets: ["nfet"].into(),
        capacitors: ["cap_x"].into(),
        resistors: ["res"].into(),
        diodes: ["dio"].into(),
    }
}

/// The refusal of `text`'s records, as a file of each kind.
fn refusal(text: &str, kinds: &[&str]) -> String {
    readers::check_records(text, "cell.ext", kinds, &cells())
        .expect_err("a refusal")
        .words
}

#[test]
fn a_record_that_magic_doesn_t_write_so_is_refused() {
    let scale = "scale 1000 1 0.5\n";
    let ext = |line: &str| format!("{scale}{line}\n");
    let cases = [
        ("unknown_kind a b c", "a record of kind unknown_kind"),
        (
            "device msubckt nfet 1",
            "device without its class, its model and its corners",
        ),
        (
            "device msubckt nfet bad 2 3 4 \"b\" \"g\" \"d\" \"s\"",
            "device without its class, its model and its corners",
        ),
        (
            "device msubckt nfet 1 2 3 4 \"b\" \"g\" \"d\"",
            "of 3 quoted terminals, not 4",
        ),
        (
            "device fet nfet 1 2 3 4 \"b\" \"g\" \"d\" \"s\"",
            "device of class fet of nfet",
        ),
        // The wrong class of a MOSFET, and an unmatched quote (!1502's
        // re-check).
        (
            "device csubckt nfet 1 2 3 4 \"b\" \"g\" \"d\" \"s\" \"",
            "device of class csubckt of nfet",
        ),
        (
            "device msubckt nfet 1 2 3 4 \"b\" \"g\" \"d\" \"s\" \"",
            "device whose parameters and terminals aren't Magic's",
        ),
        ("substrate", "substrate record whose words aren't Magic's"),
        (
            "node \"a\" 0 0 bad 4 m1",
            "node record whose words aren't Magic's",
        ),
        (
            "node a 0 0 3 4 m1",
            "node record whose words aren't Magic's",
        ),
        (
            "node \"a\"junk\" 0 0 3 4 m1",
            "node record whose words aren't Magic's",
        ),
        ("equiv", "equiv record whose words aren't Magic's"),
        ("cap \"a\" \"b\" x", "cap record whose words aren't Magic's"),
    ];
    for (line, why) in cases {
        let words = refusal(&ext(line), &readers::EXT_KINDS);
        assert!(words.starts_with("cell.ext:2: "), "{words}");
        assert!(words.contains(why), "{line}: {words}");
    }
    // A record of a .ext file's kind in a .res.ext file, and a file of no
    // scale or of two.
    assert!(
        refusal(&ext("port \"a\" 0 0 0 1 1 m1"), &readers::RES_EXT_KINDS).contains("of kind port")
    );
    assert!(refusal("tech gf180mcuD\n", &readers::EXT_KINDS).contains("0 scale records"));
    assert!(refusal(&ext(scale), &readers::EXT_KINDS).contains("2 scale records"));
    // A bare rnode in a .res.ext file, and a bare scale (!1502's re-check).
    assert!(refusal(&ext("rnode"), &readers::RES_EXT_KINDS).contains("rnode record whose words"));
    assert!(refusal("scale\n", &readers::EXT_KINDS).contains("scale record whose words"));
    // Magic's records as it writes them pass, the scale given back.
    let written = "\
tech gf180mcuD
scale 1000 1 0.5
node \"a\" 1 2 10 20 m1 0 0
device msubckt nfet 1 2 3 4 l=1 w=2 \"b\" \"g\" 2 0 \"d\" 1 2,3 \"s\" 1 2,3
device ndiode dio 1 2 3 4 a=1 p=2 \"b\" \"g\" 2 0 \"d\" 0 0
equiv \"b\" \"a\"
";
    assert_eq!(
        readers::check_records(written, "cell.ext", &readers::EXT_KINDS, &cells()),
        Ok(["scale", "1000", "1", "0.5"].map(String::from).to_vec())
    );
}

#[test]
fn a_mim_capacitor_without_its_size_is_refused() {
    let netlist = spice("a b", &["XC1 a b cap_x w=3 l=4"]);
    let ext = "device csubckt cap_x 2 4 10 20 w=6 \"sub\" \"a\" 1 \"b\" 1\n";
    let refused = readers::plate_points(&netlist, ext, "", 0.5, &pdk()).unwrap_err();
    assert!(
        refused.words.contains("without its width and length"),
        "{}",
        refused.words
    );
}

#[test]
fn a_diode_factor_below_1_is_refused() {
    // Of 0, though the other factor is 1, where no division by it is made
    // (!1502's re-check).
    let mut pdk = pdk();
    pdk.diode_classes[0]
        .spice
        .get_or_insert_default()
        .extracted_area_factor = 0;
    pdk.diode_classes[0]
        .spice
        .get_or_insert_default()
        .extracted_perimeter_factor = 1;
    let netlist = spice("a b", &["XD1 a b dio area=1e-12 pj=4e-06"]);
    let refused = in_netlist_units(&netlist, &pdk).unwrap_err();
    assert_eq!(
        refused.words,
        "the diode class of dio has an extracted area factor of 0, where it is 1 at least"
    );
}
