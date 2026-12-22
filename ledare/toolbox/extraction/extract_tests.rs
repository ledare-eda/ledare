// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The extraction's steps held to extraction.py's, floating.py's and
//! eda.py's on texts of Magic's files, each answer worked from the Python.

use std::collections::{HashMap, HashSet};

use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use magic_netlist::{Card as Parsed, Item, Spice, Vocabulary};
use pdk_rust_proto::ledare::{
    CapacitorClass, DiodeClass, DiodeSpice, Pdk, ResistorClass, SpiceGeometry,
};

use crate::extract::{in_netlist_units, stated_exclusions, unconnected_pins};
use crate::{floating, named, readers};
use extraction_cards::marks;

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
            cell("nfet_03v3", &["w", "l"]),
            cell("cap_x", &["w", "l"]),
            cell("dio", &["area", "pj"]),
            cell("res_fixed", &["l"]),
            cell("res_wl", &["r_width", "r_length"]),
        ]
        .into(),
        // The diode a model too, of a D card, as GF180MCU writes its
        // diodes.
        models: [cell("dio", &["area", "pj"])].into(),
    };
    magic_netlist::parse("top", &text, &vocabulary, true).expect("a netlist")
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
        net_names::Raised::new("ValueError", "'x' isn't a number")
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
        &["XM2 a g b vss nfet", "XM1 b g a vss nfet", "R1 a b 5"],
    );
    let found = readers::points(&netlist, res_ext, 0.5, &simulation()).expect("points");
    // 0.5 um a unit: (10, 30) is (5000, 15000) nm.
    assert_eq!(
        found,
        [
            ("XM1".to_string(), 5000, 15000),
            ("XM2".to_string(), 10000, 5000)
        ]
    );
}

#[test]
fn transistors_in_parallel_are_paired_by_their_width_and_length() {
    // The lines that Magic writes of gf180mcuD's devices at 5 nm a unit:
    // four in parallel on one gate, source and drain, two alike, one twice as
    // wide and one twice as long, one of them with its gate along x and its
    // terminals the other way round. By their nodes alone the wide one, X0,
    // would take the first corner, X1's.
    let res_ext = "\
scale 1000 1 0.5
device msubckt nfet_03v3 -860 341 -859 342  \"vss\" \"g\" 400 0 \"vss\" 200 35200,976 \"y\" 200 20800,504
device msubckt nfet_03v3 -556 341 -555 342  \"vss\" \"g\" 400 0 \"y\" 200 20800,504 \"vss\" 200 20800,504
device msubckt nfet_03v3 -252 341 -251 342  \"vss\" \"g\" 400 0 \"y\" 400 20800,504 \"vss\" 400 20800,504
device msubckt nfet_03v3 52 341 53 342  \"vss\" \"g\" 800 0 \"vss\" 200 20800,504 \"y\" 200 20800,504
";
    let netlist = spice(
        "vss g y",
        &[
            "X0 y g vss vss nfet_03v3 w=2u l=1u",
            "X1 vss g y vss nfet_03v3 w=1u l=2u",
            "X2 y g vss vss nfet_03v3 w=1u l=1u",
            "X3 vss g y vss nfet_03v3 w=1u l=1u",
        ],
    );
    let cards = CardFormat {
        length_unit_m: 1.0,
        ..Default::default()
    };
    let found = readers::points(&netlist, res_ext, 0.005, &cards).expect("points");
    assert_eq!(
        found,
        [
            ("X0".to_string(), -1260, 1705),
            ("X1".to_string(), 260, 1705),
            ("X2".to_string(), -4300, 1705),
            ("X3".to_string(), -2780, 1705),
        ]
    );
}

/// Cards' facts whose netlists' lengths are in µm.
fn simulation() -> CardFormat {
    CardFormat {
        length_unit_m: 1e-6,
        ..Default::default()
    }
}

fn pdk() -> Pdk {
    let mut pdk = Pdk::default();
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
    // A resistor class of a fixed width whose card adds 160 nm to the length
    // that Magic measures, as SKY130's poly_high's, and one whose card writes
    // both as measured, by names of its own, as GF180MCU's.
    pdk.resistor_classes.push(ResistorClass {
        name: "fixed".into(),
        cell: "res_fixed".into(),
        fixed_width_nm: 350,
        extracted_length_added_nm: 160,
        spice: SpiceGeometry {
            length: "l".into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    });
    pdk.resistor_classes.push(ResistorClass {
        name: "sized".into(),
        cell: "res_wl".into(),
        spice: SpiceGeometry {
            width: "r_width".into(),
            length: "r_length".into(),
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
    let found =
        readers::plate_points(&netlist, ext, res_ext, 0.5, &pdk(), &simulation()).expect("plates");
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

/// Magic's CIF scale of 5 nm a unit, as it prints it of a single-precision
/// float.
const FIVE_NM: f64 = 0.004999999888241291;

/// `pdk()`, its diode's card printing as SKY130's does: its area in µm²
/// times 1e12 and its perimeter in µm times 1e6, of `simulation()`'s unit of
/// length, µm.
fn diode_pdk() -> Pdk {
    let mut pdk = pdk();
    let spice = pdk.diode_classes[0].spice.get_or_insert_default();
    spice.extracted_area_factor = 1_000_000_000_000;
    spice.extracted_perimeter_factor = 1_000_000;
    pdk
}

/// A card's name and its junction, its area in nm² and its perimeter in nm.
type Junction = (String, (i64, i64));

/// The head of a SKY130 .ext file as pinned Magic writes it of a diode of
/// `diode_pdk()`'s: its style's `lambda 1E6` 500,000 units a lambda, so that
/// ext2spice scales a length by 5000, and its parameters' factors, which it
/// prints with `%g`.
const SKY130_HEAD: &str = "scale 1000 1 500000\nparameters dio a=area*1e+12 p=pj*1e+06\n";

/// GF180MCU's: 0.5 units a lambda, its parameters of no factor, which
/// ext2spice prints in metres with an SI suffix.
const GF180_HEAD: &str = "scale 1000 1 0.5\nparameters dio a=area p=pj\n";

/// `readers::diode_junctions` of `cards`, a netlist of `pins`, and the
/// records `ext`, after SKY130's head, and `res_ext`, at 5 nm a unit, of
/// `diode_pdk()`.
fn junctions(
    pins: &str,
    cards: &[&str],
    ext: &str,
    res_ext: &str,
) -> Result<Vec<Junction>, net_names::Raised> {
    junctions_of(SKY130_HEAD, pins, cards, ext, res_ext)
}

/// `junctions`, of the .ext file's head `head`.
fn junctions_of(
    head: &str,
    pins: &str,
    cards: &[&str],
    ext: &str,
    res_ext: &str,
) -> Result<Vec<Junction>, net_names::Raised> {
    let netlist = spice(pins, cards);
    let ext = format!("{head}{ext}");
    let found = readers::diode_junctions(&netlist, &ext, res_ext, FIVE_NM, &diode_pdk())?;
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort();
    Ok(found)
}

#[test]
fn a_diode_s_junction_is_its_device_record_s_exact_where_its_card_rounds_it() {
    // SKY130's records of a diode 1.005 um square (201 units): its card
    // prints 1.01002 um², its records 40401 units squared, 1,010,025 nm².
    // X1 is on nets of no network, which the .res.ext file doesn't write;
    // X2 is 10 um square, where the float scale squared is off by 4.5 nm².
    let ext = "\
device msubckt dio -100 0 -99 1 a=40401 p=804 \"None\" \"g\" 340 0 \"vss\" 0 0
device msubckt dio 300 0 301 1 a=4 p=8 \"None\" \"a\" 0 0 \"b#\" 0 0
device msubckt dio 500 0 501 1 a=4000000 p=8000 \"None\" \"c\" 0 0 \"d\" 0 0
";
    let res_ext = "\
device msubckt dio -100 0 -99 1  \"None\" \"g.t0\" 1484 0 \"vss.t0\" -556 0
";
    assert_eq!(
        junctions(
            "vss g",
            &[
                "X0 vss.t0 g.t0 dio pj=4.02e+06 area=1.01002e+12",
                "X1 b a dio pj=40000 area=1e+08",
                "X2 c d dio pj=4e+07 area=1e+14",
            ],
            ext,
            res_ext,
        ),
        Ok(vec![
            ("X0".to_string(), (1_010_025, 4020)),
            ("X1".to_string(), (100, 40)),
            ("X2".to_string(), (100_000_000, 40_000)),
        ])
    );
}

#[test]
fn diodes_in_parallel_are_paired_by_what_their_cards_print() {
    // X2, 2 um square, before X3, 1 um square, by name; its record after
    // X3's by corner.
    let ext = "\
device msubckt dio 0 10 1 11 a=40000 p=800 \"None\" \"a\" 0 0 \"b\" 0 0
device msubckt dio 0 20 1 21 a=160000 p=1600 \"None\" \"a\" 0 0 \"b\" 0 0
";
    assert_eq!(
        junctions(
            "a b",
            &[
                "X2 b a dio pj=8e+06 area=4e+12",
                "X3 b a dio pj=4e+06 area=1e+12",
            ],
            ext,
            "",
        ),
        Ok(vec![
            ("X2".to_string(), (4_000_000, 8000)),
            ("X3".to_string(), (1_000_000, 4000)),
        ])
    );
    // Pinned Magic's records of two SKY130 diodes in parallel, 850 by 602
    // and 843 by 607 units, whose areas, 12,792,500 and 12,792,525 nm²,
    // print alike, 1.27925e+13, and whose perimeters, 14,520 and 14,500 nm,
    // don't: each card is the record of its perimeter, where an order of
    // the areas and then the perimeters swapped them.
    let ext = "\
device msubckt dio -100 0 -99 1 a=511700 p=2904 \"None\" \"g\" 340 0 \"vss\" 0 0
device msubckt dio -200 0 -199 1 a=511701 p=2900 \"None\" \"g\" 340 0 \"vss\" 0 0
";
    let res_ext = "\
device msubckt dio -100 0 -99 1  \"None\" \"g.t0\" 1484 0 \"vss.t0\" -556 0
device msubckt dio -200 0 -199 1  \"None\" \"g.t0\" 1484 0 \"vss.t0\" -556 0
";
    assert_eq!(
        junctions(
            "vss g",
            &[
                "X0 vss.t0 g.t0 dio pj=1.452e+07 area=1.27925e+13",
                "X1 vss.t0 g.t0 dio pj=1.45e+07 area=1.27925e+13",
            ],
            ext,
            res_ext,
        ),
        Ok(vec![
            ("X0".to_string(), (12_792_500, 14_520)),
            ("X1".to_string(), (12_792_525, 14_500)),
        ])
    );
}

#[test]
fn diodes_in_parallel_whose_cards_print_two_junctions_alike_are_refused() {
    // 715 by 715 and 714 by 716 units: 12,780,625 and 12,780,600 nm², each
    // printed 1.27806e+13 on SKY130, of one perimeter, 14,300 nm: a print
    // collision, a known limit.
    let ext = "\
device msubckt dio 0 10 1 11 a=511225 p=2860 \"None\" \"a\" 0 0 \"b\" 0 0
device msubckt dio 0 20 1 21 a=511224 p=2860 \"None\" \"a\" 0 0 \"b\" 0 0
";
    let refused = junctions(
        "a b",
        &[
            "X0 a b dio pj=1.43e+07 area=1.27806e+13",
            "X1 a b dio pj=1.43e+07 area=1.27806e+13",
        ],
        ext,
        "",
    )
    .expect_err("a tie");
    assert_eq!(
        refused.words,
        "can't tell which junction is whose: the diode cards X0, X1 of dio on a, b print \
         area=1.27806e+13 pj=1.43e+07, which ext2spice prints alike of the junctions of Magic's \
         .ext file's records 12780600 nm² and 14300 nm at (0, 100) nm, printed area=1.27806e+13 \
         pj=1.43e+07; 12780625 nm² and 14300 nm at (0, 50) nm, printed area=1.27806e+13 \
         pj=1.43e+07"
    );
    // Two of one junction are alike, whichever record each card is.
    let ext = "\
device msubckt dio 0 10 1 11 a=511225 p=2860 \"None\" \"a\" 0 0 \"b\" 0 0
device msubckt dio 0 20 1 21 a=511225 p=2860 \"None\" \"a\" 0 0 \"b\" 0 0
";
    assert_eq!(
        junctions(
            "a b",
            &[
                "X0 a b dio pj=1.43e+07 area=1.27806e+13",
                "X1 a b dio pj=1.43e+07 area=1.27806e+13",
            ],
            ext,
            "",
        ),
        Ok(vec![
            ("X0".to_string(), (12_780_625, 14_300)),
            ("X1".to_string(), (12_780_625, 14_300)),
        ])
    );
}

#[test]
fn a_record_that_no_card_is_and_a_card_that_no_record_is_are_refused() {
    let one = "device msubckt dio 0 10 1 11 a=40000 p=800 \"None\" \"a\" 0 0 \"b\" 0 0\n";
    let card = ["X0 a b dio pj=4e+06 area=1e+12"];
    // A second record of the card's junction on its nodes, and one on nodes
    // of no card.
    for (ext, words) in [
        (
            format!(
                "{one}device msubckt dio 0 20 1 21 a=40000 p=800 \"None\" \"a\" 0 0 \"b\" 0 0\n"
            ),
            "Magic's .ext file records 2 diodes of dio on a, b of 1000000 nm² and 4000 nm, at \
             (0, 100) nm, (0, 50) nm, which 1 cards are",
        ),
        (
            format!(
                "{one}device msubckt dio 0 20 1 21 a=40000 p=800 \"None\" \"c\" 0 0 \"d\" 0 0\n"
            ),
            "Magic's .ext file records 1 diodes of dio on c, d of 1000000 nm² and 4000 nm, at \
             (0, 100) nm, which 0 cards are",
        ),
    ] {
        let refused = junctions("a b", &card, &ext, "").expect_err(words);
        assert_eq!(refused.words, words);
    }
    // A card of no record on its nodes, and one of no record of what it
    // prints, which names the records there and what each prints.
    let refused = junctions("a b", &[card[0], "X1 c e dio pj=4e+06 area=1e+12"], one, "")
        .expect_err("a card of no record");
    assert_eq!(
        refused.words,
        "the diode card X1 of dio on c, e prints area=1e+12 pj=4e+06, which ext2spice prints of \
         no record of Magic's .ext file of a device of the cell on the nodes: it records none \
         there"
    );
    let refused = junctions("a b", &["X0 a b dio pj=4e+06 area=1.00001e+12"], one, "")
        .expect_err("a card of no record of its print");
    assert_eq!(
        refused.words,
        "the diode card X0 of dio on a, b prints area=1.00001e+12 pj=4e+06, which ext2spice \
         prints of no record of Magic's .ext file of a device of the cell on the nodes: its \
         records there are 1000000 nm² and 4000 nm at (0, 50) nm, printed area=1e+12 pj=4e+06"
    );
    // Two cards of one record.
    let refused = junctions("a b", &[card[0], "X1 b a dio pj=4e+06 area=1e+12"], one, "")
        .expect_err("two cards of one record");
    assert_eq!(
        refused.words,
        "the diode cards X0, X1 of dio on a, b print the junction of 1000000 nm² and 4000 nm, \
         which Magic's .ext file records 1 of, at (0, 50) nm"
    );
}

/// SKY130's diode 21.505 by 26.205 um, 4301 by 5241 units, 22,541,541
/// units squared, as pinned Magic extracts it: EFbuild.c reads its area
/// through a float, 22,541,540, so ext2spice prints `area=5.63538e+14`,
/// where its exact 563,538,525 nm² prints 5.63539e+14, 525 nm² outside a
/// window of its sixth digit. Its card is its record, of its exact junction
/// (the review's reproduction, sky.ext and sky.spice).
#[test]
fn a_large_sky130_diode_is_its_record_as_magic_prints_its_float_area() {
    let ext = "device msubckt dio 0 0 1 1 a=22541541 p=19084 \"None\" \"k\" 240 0 \"vss\" 0 0\n";
    assert_eq!(
        junctions(
            "k vss",
            &["X0 vss k dio pj=9.542e+07 area=5.63538e+14"],
            ext,
            "",
        ),
        Ok(vec![("X0".to_string(), (563_538_525, 95_420))])
    );
}

/// Two GF180MCU diodes in parallel, 511,224 and 511,225 units squared of
/// one perimeter, as pinned Magic extracts them: ext2spice prints each area
/// with an SI suffix to five decimals, `12.7806p` and `12.78062p`, so each
/// card is its own record, no tie (the review's reproduction, pair.ext and
/// pair.spice).
#[test]
fn gf180_diodes_in_parallel_are_their_records_by_their_si_prints() {
    let ext = "\
device ndiode dio 1000 0 1001 1 a=511224 p=2860 \"VSUBS\" \"k\" 240 0 \"VSUBS\" 0 0
device ndiode dio 0 0 1 1 a=511225 p=2860 \"VSUBS\" \"k\" 240 0 \"VSUBS\" 0 0
";
    assert_eq!(
        junctions_of(
            GF180_HEAD,
            "k",
            &[
                "D0 VSUBS k dio pj=14.3u area=12.7806p",
                "D1 VSUBS k dio pj=14.3u area=12.78062p",
            ],
            ext,
            "",
        ),
        Ok(vec![
            ("D0".to_string(), (12_780_600, 14_300)),
            ("D1".to_string(), (12_780_625, 14_300)),
        ])
    );
}

/// ext2spice's print of a factored parameter, C's `%g`: six significant
/// digits, halves to even of the double's exact value, its exponent of two
/// digits, which Python's `g` is (`python_format::format_g`). Its print with
/// an SI suffix is the port's, which `//third_party/magic:ext2spice_test`
/// holds.
#[test]
fn magic_prints_a_factored_parameter_as_c_s_g() {
    for (value, printed) in [
        (0.0, "0"),
        (1e-5, "1e-05"),
        (1.5e-5, "1.5e-05"),
        (0.0001, "0.0001"),
        (0.000123456789, "0.000123457"),
        (123456.5, "123456"),
        (999999.5, "1e+06"),
        (4.02e6, "4.02e+06"),
        (1e14, "1e+14"),
        (-2.5, "-2.5"),
    ] {
        assert_eq!(python_format::format_g(value), printed, "{value}");
    }
}

/// A cell whose `parameters` record declares its junction by indexed keys,
/// `a0` and `p0`, is refused, naming the cell and the keys: pinned Magic
/// still writes the device's record by `a` and `p`, `a=40401 p=804` of the
/// rounded SKY130 diode, and its card's junction as 0, `perim=0 area=0`,
/// beside `p=804 a=40401`, which the netlist's reader refuses before this,
/// as the review's replay showed, so the extraction reads a diode's junction
/// of `a` and `p` alone. The card here gives only its zeros.
#[test]
fn a_junction_declared_by_indexed_keys_is_refused() {
    let head = "scale 1000 1 500000\nparameters dio a0=area*1e+12 p0=pj*1e+06\n";
    let ext = "device msubckt dio 0 10 1 11 a=40401 p=804 \"None\" \"a\" 0 0 \"b\" 0 0\n";
    let refused =
        junctions_of(head, "a b", &["X0 a b dio pj=0 area=0"], ext, "").expect_err("indexed keys");
    assert_eq!(
        refused.words,
        "Magic's .ext file declares the junction of dio by the indexed keys a0, p0, where the \
         extraction reads a diode's junction of `a` and `p` alone: parameters dio \
         a0=area*1e+12 p0=pj*1e+06"
    );
}

#[test]
fn a_diode_s_record_without_its_junction_or_a_unit_under_a_picometre_is_refused() {
    let netlist = spice("a b", &["X0 a b dio pj=4e+06 area=1e+12"]);
    for record in ["p=800", "a=40000", "a=40000 p=0", "a=4.5 p=800"] {
        let ext = format!("device msubckt dio 0 0 1 1 {record} \"None\" \"a\" 0 0 \"b\" 0 0\n");
        let refused =
            readers::diode_junctions(&netlist, &ext, "", FIVE_NM, &diode_pdk()).expect_err(record);
        assert!(
            refused.words.contains("without its area and perimeter"),
            "{}",
            refused.words
        );
    }
    let refused =
        readers::diode_junctions(&netlist, "", "", 1e-7, &diode_pdk()).expect_err("a unit");
    assert!(
        refused.words.contains("under a picometre"),
        "{}",
        refused.words
    );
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
fn a_zero_coupling_is_omitted_when_both_nodes_appear_on_other_cards() {
    // 1e-12 fF through a floating node, under 1e-21 F: both nodes are already
    // on XM1, so the zero-valued Cf card is not written.
    let netlist = spice(
        "a b",
        &["XM1 a b b b nfet", "C1 a f 1e-12f", "C2 f b 1e-12f"],
    );
    let (found, taken) = floating::eliminate(&netlist, &HashSet::new()).expect("eliminated");
    assert_eq!(taken, floating::Taken { nodes: 1, pairs: 0 });
    assert_eq!(texts(&found), ["XM1 a b b b nfet"]);

    // (a, b) is under 1e-21 F and sorts ahead of nonzero (a, vss) and (b, vss):
    // both nodes are already covered by those nonzero Cf cards, so (a, b) is
    // still omitted.
    let covered_by_nonzero = spice(
        "a b vss",
        &["C0 a f 0.001f", "C1 b f 0.001f", "C2 f vss 1.5f"],
    );
    let (found, taken) =
        floating::eliminate(&covered_by_nonzero, &HashSet::new()).expect("eliminated");
    assert_eq!(taken, floating::Taken { nodes: 1, pairs: 2 });
    assert_eq!(
        texts(&found),
        ["Cf0 a vss 0.000998668442f", "Cf1 b vss 0.000998668442f"]
    );

    // An existing zero card from Magic stays as Magic wrote it.
    let existing_zero = spice(
        "a b vss",
        &[
            "C0 a b 0",
            "C1 a f 0.001f",
            "C2 b f 0.001f",
            "C3 f vss 1.5f",
        ],
    );
    let (found, taken) = floating::eliminate(&existing_zero, &HashSet::new()).expect("eliminated");
    assert_eq!(taken, floating::Taken { nodes: 1, pairs: 3 });
    assert_eq!(
        texts(&found),
        [
            "C0 a b 0",
            "Cf0 a vss 0.000998668442f",
            "Cf1 b vss 0.000998668442f",
        ]
    );
}

#[test]
fn a_zero_coupling_is_kept_only_when_a_node_would_otherwise_have_no_card() {
    // Two 1e-6 fF capacitors in series through a floating node give 5e-22 F:
    // neither pin appears on any other card, so the zero card stays.
    let isolated = spice("a b", &["C0 a f 1e-6f", "C1 f b 1e-6f"]);
    let (found, taken) = floating::eliminate(&isolated, &HashSet::new()).expect("eliminated");
    assert_eq!(taken, floating::Taken { nodes: 1, pairs: 1 });
    assert_eq!(texts(&found), ["Cf0 a b 0"]);
    assert!(unconnected_pins(&found).is_empty());

    // An uncovered node with multiple zero couplings to already-covered nodes
    // keeps at most one zero card (the first in sorted pair order).
    let multi = spice(
        "a x y",
        &[
            "XM1 x y y y nfet",
            "C0 a f 1e-12f",
            "C1 x f 1e-12f",
            "C2 y f 1e-12f",
        ],
    );
    let (found, taken) = floating::eliminate(&multi, &HashSet::new()).expect("eliminated");
    assert_eq!(taken, floating::Taken { nodes: 1, pairs: 1 });
    assert_eq!(texts(&found), ["XM1 x y y y nfet", "Cf0 a x 0"]);
    assert!(unconnected_pins(&found).is_empty());

    // Four uncovered pins with sub-threshold synthesized pairs a-b, a-c, b-d:
    // the forward pass provisionally keeps all three, and the pruning pass
    // drops a-b because a-c and b-d already cover every pin.
    let four = spice(
        "a b c d",
        &[
            "C0 a f0 1e-6f",
            "C1 f0 b 1e-6f",
            "C2 a f1 1e-6f",
            "C3 f1 c 1e-6f",
            "C4 b f2 1e-6f",
            "C5 f2 d 1e-6f",
        ],
    );
    let (found, taken) = floating::eliminate(&four, &HashSet::new()).expect("eliminated");
    assert_eq!(taken, floating::Taken { nodes: 3, pairs: 2 });
    assert_eq!(texts(&found), ["Cf0 a c 0", "Cf1 b d 0"]);
    assert!(unconnected_pins(&found).is_empty());

    // A provisionally kept zero pair between an already-covered node `a` and
    // an uncovered node `b` is pruned once `b-c` covers both `b` and `c`.
    let bridge = spice(
        "a b c",
        &[
            "XM1 a a a a nfet",
            "C0 a f0 1e-6f",
            "C1 f0 b 1e-6f",
            "C2 b f1 1e-6f",
            "C3 f1 c 1e-6f",
        ],
    );
    let (found, taken) = floating::eliminate(&bridge, &HashSet::new()).expect("eliminated");
    assert_eq!(taken, floating::Taken { nodes: 2, pairs: 1 });
    assert_eq!(texts(&found), ["XM1 a a a a nfet", "Cf0 b c 0"]);
    assert!(unconnected_pins(&found).is_empty());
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
fn named_nets_keeps_suffix_shaped_ext_nets_apart_and_refuses_subnode_collisions() {
    // An `ext` net `foo.a0` is its own net, not a resistor-network subnode of
    // `foo`: even with more capacitance than `foo`'s own network nodes, it
    // keeps its own label (`bar`) and is not merged into `foo`.
    let ext = "\
node \"foo\" 1 2 10 20 m1 0 0
node \"foo.a0\" 1 2 30 40 m1 0 0
";
    let named_ext = "\
node \"top_foo\" 1 2 10 20 m1 0 0
node \"bar\" 1 2 30 40 m1 0 0
";
    let netlist = spice(
        "vss",
        &[
            "R1 foo.t0 foo.n1 5",
            "C1 foo.t0 vss 1f",
            "C2 foo.a0 vss 10f",
        ],
    );
    let found = named::named_nets(&netlist, ext, named_ext).expect("named");
    assert_eq!(
        texts(&found),
        [
            "R1 top_foo top_foo.n1 5",
            "C1 top_foo vss 1f",
            "C2 bar vss 10f",
        ]
    );

    // If renaming a split net's subnode (`a_1_2.n0` -> `XCTL.n0`) would
    // collide with another net (`a_3_4#` -> `XCTL.n0`), `named_nets` refuses
    // instead of silently shorting the two nets together.
    let ext = "\
node \"a_1_2#\" 1 2 10 20 m1 0 0
node \"a_3_4#\" 1 2 30 40 m1 0 0
";
    let named_ext = "\
node \"XCTL\" 1 2 10 20 m1 0 0
node \"XCTL.n0\" 1 2 30 40 m1 0 0
";
    let colliding = spice(
        "vss",
        &[
            "R1 a_1_2.t0 a_1_2.n0 5",
            "C1 a_1_2.t0 vss 2f",
            "C2 a_3_4# vss 1f",
        ],
    );
    let err = named::named_nets(&colliding, ext, named_ext).unwrap_err();
    assert_eq!(err.class, net_names::NAMES_ERROR);
    assert_eq!(
        err.words,
        "nodes a_1_2.n0 and a_3_4# are both named XCTL.n0: a resistor network's node collides \
         with another net"
    );

    // Case-only collisions (`XCTL.n0` vs `XCTL.N0`) are identical in SPICE and
    // are refused alike.
    let named_ext_case = "\
node \"XCTL\" 1 2 10 20 m1 0 0
node \"XCTL.N0\" 1 2 30 40 m1 0 0
";
    let err = named::named_nets(&colliding, ext, named_ext_case).unwrap_err();
    assert_eq!(err.class, net_names::NAMES_ERROR);
    assert_eq!(
        err.words,
        "nodes a_1_2.n0 (XCTL.n0) and a_3_4# (XCTL.N0) differ only in case, which SPICE does not \
         distinguish: a resistor network's node collides with another net"
    );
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
        marks::own_fill_line(3, 2),
        "* ledare: own fill 3 squares, 2 stated exclusions\n"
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
    use pdk_rust_proto::ledare::{GdsLayer, Layer};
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
    let count = stated_exclusions(&bytes, &pdk).expect("counted");
    // mid's own 3 times, leaf's under each of them.
    assert_eq!(count, 6);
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
    // Commit d01216bf7: four couplings in Magic's order, whose total that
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
        // The wrong class of a MOSFET, and an unmatched quote (commit d01216bf7's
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
    // A bare rnode in a .res.ext file, and a bare scale (commit d01216bf7).
    assert!(refusal(&ext("rnode"), &readers::RES_EXT_KINDS).contains("rnode record whose words"));
    assert!(refusal("scale\n", &readers::EXT_KINDS).contains("scale record whose words"));
    // A number with an underscore, which Python's float read and Magic never
    // writes.
    for scale in ["scale 1_000 1 0.5\n", "scale 1000 1 0.5_0\n"] {
        let words = refusal(scale, &readers::EXT_KINDS);
        assert!(words.starts_with("cell.ext:1: "), "{words}");
        assert!(
            words.contains("scale record whose words"),
            "{scale:?}: {words}"
        );
    }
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

/// The .ext file's head of `resistor_points`' tests, GF180MCU's scale, 5 nm
/// a unit, which ext2spice prints in metres, and its declaration of
/// `res_fixed`, which adds 32 units to its length, 160 nm, as its class
/// does; `res_wl` as measured, by its own names.
const RESISTORS_HEAD: &str = "\
scale 1000 1 0.5
parameters res_fixed l=l+32
parameters res_wl l=r_length w=r_width
";

/// The .ext file's devices of `resistor_points`' tests: two of `res_fixed`
/// of 5 um as Magic measures them, 5.16 um on their cards, two more in
/// parallel, one of `res_wl`, 10 um by 1 um, and two in parallel of 1 mm
/// and 1.000005 mm, which ext2spice prints alike, `r_length=1m`.
const RESISTORS_EXT: &str = "\
device rsubckt res_fixed 2 4 3 5 l=1000 \"sub\" \"b1#\" 0 0 \"a\" 1 0 \"b\" 1 0
device rsubckt res_fixed 40 4 41 5 l=1000 \"sub\" \"b2#\" 0 0 \"a\" 1 0 \"b\" 1 0
device rsubckt res_fixed 100 4 101 5 l=1000 \"sub\" \"b5#\" 0 0 \"g\" 1 0 \"h\" 1 0
device rsubckt res_fixed 60 4 61 5 l=1000 \"sub\" \"b6#\" 0 0 \"g\" 1 0 \"h\" 1 0
device rsubckt res_wl 80 4 81 5 l=2000 w=200 \"sub\" \"b3#\" 0 0 \"c\" 1 0 \"d\" 1 0
device rsubckt res_wl 300 4 301 5 l=200001 w=200 \"sub\" \"b8#\" 0 0 \"p\" 1 0 \"q\" 1 0
device rsubckt res_wl 200 4 201 5 l=200000 w=200 \"sub\" \"b7#\" 0 0 \"p\" 1 0 \"q\" 1 0
";

/// The .res.ext file's: each terminal's node, the substrate, the body and
/// the two terminals in Magic's order.
const RESISTORS_RES_EXT: &str = "\
device rsubckt res_fixed 40 4 41 5 \"sub\" \"b2#\" 0 0 \"a.t1\" 1 0 \"b\" 1 0
device rsubckt res_fixed 2 4 3 5 \"sub\" \"b1#\" 0 0 \"a.t0\" 1 0 \"b\" 1 0
device rsubckt res_fixed 100 4 101 5 \"sub\" \"b5#\" 0 0 \"g.t0\" 1 0 \"h\" 1 0
device rsubckt res_fixed 60 4 61 5 \"sub\" \"b6#\" 0 0 \"g.t0\" 1 0 \"h\" 1 0
device rsubckt res_wl 80 4 81 5 \"sub\" \"b3#\" 0 0 \"c\" 1 0 \"d.t2#\" 1 0
device rsubckt res_wl 300 4 301 5 \"sub\" \"b8#\" 0 0 \"p.t0\" 1 0 \"q\" 1 0
device rsubckt res_wl 200 4 201 5 \"sub\" \"b7#\" 0 0 \"p.t0\" 1 0 \"q\" 1 0
";

#[test]
fn a_resistor_is_its_device_s_of_its_nodes_and_size_as_ext2spice_prints_it() {
    // Each card of its nodes, the source, the drain and the substrate, of
    // its size as ext2spice prints its record's: the length that Magic
    // measured with what its class adds, and the width that it measured
    // where its class writes one; two in parallel paired in the order of
    // their names and corners, also where their sizes differ and print
    // alike; one that no device is written again of has no point.
    let netlist = spice(
        "a b",
        &[
            "XR2 a.t1 b sub res_fixed l=5.16u",
            "XR1 a.t0 b sub res_fixed l=5.16u",
            "XR6 g.t0 h sub res_fixed l=5.16u",
            "XR5 g.t0 h sub res_fixed l=5.16u",
            "XR3 c d.t2 sub res_wl r_width=1u r_length=10u",
            "XR4 e f sub res_wl r_width=1u r_length=10u",
            "XR8 p.t0 q sub res_wl r_width=1u r_length=1m",
            "XR7 p.t0 q sub res_wl r_width=1u r_length=1m",
            "XC1 a b cap_x w=3 l=4",
        ],
    );
    let found = readers::resistor_points(
        &netlist,
        &format!("{RESISTORS_HEAD}{RESISTORS_EXT}"),
        RESISTORS_RES_EXT,
        0.005,
        &pdk(),
    )
    .expect("points");
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort();
    assert_eq!(
        found,
        [
            ("XR1".to_string(), (10, 20)),
            ("XR2".to_string(), (200, 20)),
            ("XR3".to_string(), (400, 20)),
            ("XR5".to_string(), (300, 20)),
            ("XR6".to_string(), (500, 20)),
            ("XR7".to_string(), (1000, 20)),
            ("XR8".to_string(), (1500, 20)),
        ]
    );
}

#[test]
fn each_pdk_s_resistor_is_joined_as_magic_writes_it() {
    // Magic 8.3.703's records of rc_lowpass's resistor, 20 um by 0.35 um on
    // sky130A and 10 um by 1 um on gf180mcuD, at its CIF scale, and its
    // cards: sky130A's record measures 19.84 um, which its card writes 160
    // nm longer (`l=l+32` of its .ext file's `parameters`), and gives no
    // width, its class's fixed one; gf180mcuD's gives both as its card
    // writes them, by the names of its own, and its record given a length
    // past a millimetre, 1000.495 um, its card prints rounded,
    // `r_length=1.00049m`. sky130A's card from 999.9 um prints its
    // length in kilo-micrometres, `l=1.00016k` of 1000.165 um, which the
    // grammar of Magic's netlist refuses (ext2spice_test.rs holds the print).
    let scale = 0.004999999888241291;
    for (cell, parameters, head, ext, res_ext, lengths, point) in [
        (
            "sky130_fd_pr__res_high_po_0p35",
            vec!["l"],
            "scale 1000 1 500000\nparameters sky130_fd_pr__res_high_po_0p35 l=l+32\n",
            "device rsubckt sky130_fd_pr__res_high_po_0p35 -1984 -416 -1983 -415 l=3968 \"vss\" \
             \"a_n1984_n416#\" 0 0 \"in\" 70 30240,1004 \"out\" 70 30240,1004",
            "device rsubckt sky130_fd_pr__res_high_po_0p35 -1984 -416 -1983 -415  \"vss.t2\" \
             \"a_n1984_n416#\" 140 0 \"in.t0\" 3968 30240,1004 \"out.t0\" 3968 30240,1004",
            vec![(
                "l=3968",
                "X1 in.t0 out.t0 vss.t2 sky130_fd_pr__res_high_po_0p35 l=20",
            )],
            (-9920, -2080),
        ),
        (
            "ppolyf_u_1k",
            vec!["r_width", "r_length"],
            "scale 1000 1 0.5\nparameters ppolyf_u_1k l=r_length w=r_width\n",
            "device rsubckt ppolyf_u_1k -1000 -122 -999 -121 l=2000 w=200 \"vss\" \
             \"a_n1000_n122#\" 0 0 \"in\" 200 24400,644 \"out\" 200 24400,644",
            "device rsubckt ppolyf_u_1k -1000 -122 -999 -121  \"vss.t2\" \"a_n1000_n122#\" \
             400 0 \"in.t0\" 2000 24400,644 \"out.t0\" 2000 24400,644",
            vec![
                (
                    "l=2000",
                    "X1 in.t0 out.t0 vss.t2 ppolyf_u_1k r_width=1u r_length=10u",
                ),
                (
                    "l=200099",
                    "X1 in.t0 out.t0 vss.t2 ppolyf_u_1k r_width=1u r_length=1.00049m",
                ),
            ],
            (-5000, -610),
        ),
    ] {
        let vocabulary = Vocabulary {
            subcircuits: [(
                cell.to_string(),
                parameters.iter().map(|p| p.to_string()).collect(),
            )]
            .into(),
            models: Default::default(),
        };
        let mut pdk = Pdk::default();
        let sky130 = parameters.len() == 1;
        pdk.resistor_classes.push(ResistorClass {
            name: "poly_high".into(),
            cell: cell.into(),
            fixed_width_nm: if sky130 { 350 } else { 0 },
            extracted_length_added_nm: if sky130 { 160 } else { 0 },
            spice: SpiceGeometry {
                width: if sky130 { "" } else { "r_width" }.into(),
                length: if sky130 { "l" } else { "r_length" }.into(),
                ..Default::default()
            }
            .into(),
            ..Default::default()
        });
        let measured = ext.split(' ').find(|word| word.starts_with("l=")).unwrap();
        for (length, card) in lengths {
            let text = format!(".subckt top in out vss\n{card}\n.ends\n");
            let netlist = magic_netlist::parse("top", &text, &vocabulary, true).expect("a netlist");
            let found = readers::resistor_points(
                &netlist,
                &format!("{head}{}\n", ext.replace(measured, length)),
                &format!("{res_ext}\n"),
                scale,
                &pdk,
            )
            .expect("points");
            assert_eq!(
                found,
                HashMap::from([("X1".to_string(), point)]),
                "{cell} {length}"
            );
        }
    }
}

#[test]
fn a_resistor_s_device_that_joins_no_card_is_refused() {
    let netlist = |cards: &[&str]| spice("a b", cards);
    let joined = |netlist: &Spice, ext: &str, res_ext: &str| {
        readers::resistor_points(
            netlist,
            &format!("{RESISTORS_HEAD}{ext}"),
            res_ext,
            0.005,
            &pdk(),
        )
    };
    let res_ext = "device rsubckt res_fixed 2 4 3 5 \"sub\" \"b1#\" 0 0 \"a\" 1 0 \"b\" 1 0\n";
    let ext = "device rsubckt res_fixed 2 4 3 5 l=1000 \"sub\" \"b1#\" 0 0 \"a\" 1 0 \"b\" 1 0\n";
    // Of another length on its card than ext2spice prints of its record:
    // 5 um, not 5.16.
    let refused = joined(&netlist(&["XR1 a b sub res_fixed l=5u"]), ext, res_ext).unwrap_err();
    assert_eq!(
        refused.words,
        "a resistor's device of Magic's resistance extraction at (10, 20) nm joins no card of \
         the netlist: res_fixed on a b sub of l=5.16u, as ext2spice prints its record, where the \
         netlist has 0 such cards, each joined to a device before it"
    );
    // Its terminals the other way round from its card's.
    let refused = joined(&netlist(&["XR1 b a sub res_fixed l=5.16u"]), ext, res_ext).unwrap_err();
    assert!(refused.words.contains("on a b sub"), "{}", refused.words);
    // Two devices where the netlist has one card.
    let two = format!(
        "{res_ext}device rsubckt res_fixed 9 4 10 5 \"sub\" \"b2#\" 0 0 \"a\" 1 0 \"b\" 1 0\n"
    );
    let ext_two = format!(
        "{ext}device rsubckt res_fixed 9 4 10 5 l=1000 \"sub\" \"b2#\" 0 0 \"a\" 1 0 \"b\" 1 0\n"
    );
    let refused = joined(&netlist(&["XR1 a b sub res_fixed l=5.16u"]), &ext_two, &two).unwrap_err();
    assert!(
        refused.words.contains("at (45, 20) nm")
            && refused.words.contains("the netlist has 1 such cards"),
        "{}",
        refused.words
    );
    // A device of the .res.ext file of no device of the .ext file there.
    let refused = joined(&netlist(&["XR1 a b sub res_fixed l=5.16u"]), "", res_ext).unwrap_err();
    assert!(
        refused
            .words
            .contains("joins no device of the .ext file there"),
        "{}",
        refused.words
    );
    // A device of the .ext file without its length, or of a class that
    // writes its width, without its width.
    let refused = joined(
        &netlist(&[]),
        "device rsubckt res_fixed 2 4 3 5 w=1 \"sub\" \"b1#\" 0 0 \"a\" 1 0 \"b\" 1 0\n",
        "",
    )
    .unwrap_err();
    assert!(
        refused.words.contains("without its length"),
        "{}",
        refused.words
    );
    let refused = joined(
        &netlist(&[]),
        "device rsubckt res_wl 2 4 3 5 l=1 \"sub\" \"b1#\" 0 0 \"a\" 1 0 \"b\" 1 0\n",
        "",
    )
    .unwrap_err();
    assert!(
        refused.words.contains("without its width"),
        "{}",
        refused.words
    );
}

#[test]
fn a_resistor_s_size_is_declared_as_its_class_states_it() {
    let netlist = spice("a b", &[]);
    let fixed = "device rsubckt res_fixed 2 4 3 5 l=1000 \"sub\" \"b1#\" 0 0 \"a\" 1 0 \"b\" 1 0\n";
    let sized =
        "device rsubckt res_wl 2 4 3 5 l=1000 w=200 \"sub\" \"b1#\" 0 0 \"a\" 1 0 \"b\" 1 0\n";
    let refused = |text: &str| {
        readers::resistor_points(&netlist, text, "", 0.005, &pdk())
            .unwrap_err()
            .words
    };
    // Its length's offset otherwise than its class adds: 30 units, 150 nm.
    assert_eq!(
        refused(&format!(
            "scale 1000 1 500000\nparameters res_fixed l=l+30\n{fixed}"
        )),
        "Magic's .ext file declares the length of res_fixed as l plus 30 of Magic's units, \
         where the PDK's resistor class fixed writes its card's l as the length that Magic \
         measures plus 160 nm"
    );
    // By a factor, or by another name, or no length at all; its width by
    // another name or not at all, where its class writes one.
    for (parameters, words) in [
        ("res_fixed l=l*2", "the length of res_fixed as l times 2"),
        ("res_fixed l=length+32", "as length plus 32"),
        ("res_fixed w=w", "no parameter of the length"),
    ] {
        let words_of = refused(&format!(
            "scale 1000 1 500000\nparameters {parameters}\n{fixed}"
        ));
        assert!(words_of.contains(words), "{words_of}");
    }
    for (parameters, words) in [
        ("res_wl l=r_length w=w", "the width of res_wl as w plus 0"),
        ("res_wl l=r_length", "no parameter of the width"),
    ] {
        let words_of = refused(&format!(
            "scale 1000 1 500000\nparameters {parameters}\n{sized}"
        ));
        assert!(words_of.contains(words), "{words_of}");
    }
    // No parameters of its cell, or no scale.
    assert!(
        refused(&format!("scale 1000 1 500000\n{fixed}"))
            .contains("declares no parameters of its size"),
    );
    assert!(refused(&format!("parameters res_fixed l=l+32\n{fixed}")).contains("and no scale"));
}

#[test]
fn a_mim_capacitor_without_its_size_is_refused() {
    let netlist = spice("a b", &["XC1 a b cap_x w=3 l=4"]);
    let ext = "device csubckt cap_x 2 4 10 20 w=6 \"sub\" \"a\" 1 \"b\" 1\n";
    let refused = readers::plate_points(&netlist, ext, "", 0.5, &pdk(), &simulation()).unwrap_err();
    assert!(
        refused.words.contains("without its width and length"),
        "{}",
        refused.words
    );
}

#[test]
fn a_diode_factor_below_1_is_refused() {
    // Of 0, though the other factor is 1, where no division by it is made
    // (commit d01216bf7).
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

/// A runfile's bytes, by the environment's name of its rlocation path.
fn runfile(name: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name).expect("the file's rlocation path");
    let file =
        (runfiles.rlocation(&path)).unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).expect("the file's bytes")
}

/// The extract section of a PDK's Magic tech file that the extraction
/// reads, by the PDK's name, among its files that the environment names.
fn extract_tech(pdk: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let paths = std::env::var(format!("{}_MAGIC", pdk.to_uppercase())).expect("the files' paths");
    let path = (paths.split(' '))
        .find(|p| p.ends_with(&format!("magic_extraction/{pdk}-extract.tech")))
        .expect("the extract section among the files");
    let file =
        (runfiles.rlocation(path)).unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).expect("the file's bytes")
}

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> Pdk {
    use buffa::Message;
    Pdk::decode_from_slice(&runfile(&name.to_uppercase())).expect("the descriptor decodes")
}

/// The devices of Magic's extraction rules `tech`, of the first style's
/// default variant `()`, which the extraction reads: each its class as
/// Magic writes it in a `.ext` file (ExtBasic.c's extDevTable, of
/// ExtTech.c's keywords) and its model.
fn magic_devices(tech: &str) -> Vec<(&'static str, String)> {
    let written = |keyword: &str| match keyword {
        "mosfet" => "mosfet",
        "capacitor" => "devcap",
        "resistor" => "devres",
        "pdiode" => "pdiode",
        "ndiode" => "ndiode",
        "subcircuit" => "subckt",
        "rsubcircuit" => "rsubckt",
        "msubcircuit" => "msubckt",
        "csubcircuit" => "csubckt",
        "bjt" => "bjt",
        other => panic!("a device keyword {other} that the test doesn't know"),
    };
    let (mut styles, mut applies) = (0, true);
    let mut found = Vec::new();
    for line in tech.lines() {
        let words: Vec<&str> = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect();
        match words.first() {
            Some(&"style") => (styles, applies) = (styles + 1, true),
            Some(&"variants") => {
                let variants = words[1..].concat();
                applies = variants.split(',').any(|v| v == "()" || v == "*");
            }
            Some(&"device") if words.len() >= 3 && styles == 1 && applies => {
                found.push((written(words[1]), words[2].to_string()));
            }
            _ => {}
        }
    }
    found
}

#[test]
fn every_class_that_magic_writes_of_a_pdks_cells_is_read() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let descriptor = descriptor(pdk);
        let cells = readers::device_cells(&descriptor);
        let tech = String::from_utf8(extract_tech(pdk)).expect("the rules' text");
        let devices = magic_devices(&tech);
        // Every cell of the descriptor's that Magic extracts: its MOSFETs',
        // its resistors', its diodes' and its capacitors' as Magic names them,
        // where that isn't the schematic's name.
        let extracted: Vec<&str> = (cells
            .mosfets
            .iter()
            .chain(&cells.resistors)
            .chain(&cells.diodes))
        .copied()
        .chain(descriptor.capacitor_classes.iter().map(|c| {
            if c.extracted_cell.is_empty() {
                c.cell.as_str()
            } else {
                c.extracted_cell.as_str()
            }
        }))
        .collect();
        for cell in &extracted {
            let classes: Vec<&str> = (devices.iter())
                .filter(|(_, model)| model == cell)
                .map(|&(class, _)| class)
                .collect();
            assert!(!classes.is_empty(), "{pdk}: Magic extracts no {cell}");
            for class in classes {
                // Read with its kind's terminals, three or four.
                let read = (3..=4).any(|terminals| {
                    let quoted: Vec<String> = (0..terminals).map(|t| format!("\"t{t}\"")).collect();
                    let text = format!(
                        "scale 1000 1 0.5\ndevice {class} {cell} 0 0 1 1 {}\n",
                        quoted.join(" 0 0 ")
                    );
                    readers::check_records(&text, "cell.ext", &readers::EXT_KINDS, &cells).is_ok()
                });
                assert!(read, "{pdk}: Magic's class {class} of {cell} isn't read");
            }
        }
    }
}

/// Whether `record`, as Magic wrote it of `pdk`'s layout, is read.
fn read(pdk: &str, record: &str) -> Result<Vec<String>, String> {
    let descriptor = descriptor(pdk);
    let text = format!("scale 1000 1 0.5\n{record}\n");
    readers::check_records(
        &text,
        "cell.ext",
        &readers::EXT_KINDS,
        &readers::device_cells(&descriptor),
    )
    .map_err(|raised| raised.words)
}

#[test]
fn a_mosfet_is_read_as_msubckt() {
    for (pdk, record) in [
        (
            "sky130A",
            "device msubckt sky130_fd_pr__nfet_01v8 73 342 74 343 l=30 w=200 \"vss\" \"clk\" 60 0 \
             \"a\" 200 5600,256 \"y\" 200 10600,506",
        ),
        (
            "gf180mcuD",
            "device msubckt pfet_06v0 -28 788 -27 789 l=56 w=400 \"vdd\" \"a\" 112 0 \"vdd\" 400 \
             35200,976 \"y\" 400 35200,976",
        ),
    ] {
        assert!(read(pdk, record).is_ok(), "{pdk}: {record}");
    }
}

#[test]
fn a_diode_is_read_as_msubckt_on_sky130a() {
    let record = "device msubckt sky130_fd_pr__diode_pw2nd_05v5 -45 0 -44 1 a=8100 p=360 \"None\" \
                  \"c\" 68 0 \"a\" 0 0";
    assert!(read("sky130A", record).is_ok());
}

#[test]
fn a_diode_is_read_as_subckt_on_sky130a() {
    // sky130A's P+ diode in an n-well, a `subcircuit` of its tech file,
    // which the check refused before 11d-1.
    let record = "device subckt sky130_fd_pr__diode_pd2nw_05v5 -45 0 -44 1 a=8100 p=360 \"None\" \
                  \"a\" 68 0 \"c\" 0 42000,836";
    assert!(read("sky130A", record).is_ok());
    // A MOSFET isn't, nor a diode of other terminals.
    let mosfet =
        "device subckt sky130_fd_pr__nfet_01v8 0 0 1 1 \"vss\" \"g\" 0 0 \"d\" 0 0 \"s\" 0 0";
    assert!(
        read("sky130A", mosfet)
            .unwrap_err()
            .contains("device of class subckt of")
    );
    let short = "device subckt sky130_fd_pr__diode_pd2nw_05v5 0 0 1 1 \"None\" \"a\" 0 0";
    assert!(
        read("sky130A", short)
            .unwrap_err()
            .contains("of 2 quoted terminals, not 3")
    );
}

#[test]
fn a_diode_is_read_as_ndiode_or_pdiode_on_gf180mcud() {
    for record in [
        "device ndiode diode_nd2ps_03v3 -45 0 -44 1 a=8100 p=360 \"a\" \"c\" 184 0 \"a\" 0 0",
        "device pdiode diode_pd2nw_03v3 -45 0 -44 1 a=8100 p=360 \"c\" \"a\" 184 0 \"c\" 0 \
         96416,1260",
    ] {
        assert!(read("gf180mcuD", record).is_ok(), "{record}");
    }
}

#[test]
fn a_mim_capacitor_is_read_as_csubckt() {
    for (pdk, record) in [
        (
            "sky130A",
            "device csubckt sky130_fd_pr__cap_mim_m3_1 -2000 -58 -1999 -57 w=4000 l=4000 \"None\" \
             \"out\" 15616 0 \"vss\" 0 16897296,16444",
        ),
        (
            "gf180mcuD",
            "device csubckt cap_mim_2f0_m4m5_noshield 7516 1108 7517 1109 l=3600 w=3600 \"None\" \
             \"n\" 13600 0 \"out\" 14400 2138880,29944",
        ),
    ] {
        assert!(read(pdk, record).is_ok(), "{pdk}: {record}");
    }
}

#[test]
fn a_resistor_is_read_as_rsubckt() {
    for (pdk, record) in [
        (
            "sky130A",
            "device rsubckt sky130_fd_pr__res_high_po_0p35 -35 16 -34 17 l=968 \"vss\" \
             \"a_n35_16#\" 0 0 \"a0\" 70 30240,1004 \"b0\" 70 30240,1004",
        ),
        (
            "gf180mcuD",
            "device rsubckt ppolyf_u_1k -500 -122 -499 -121 l=1000 w=200 \"vss\" \"a_n500_n122#\" \
             0 0 \"a0\" 200 24400,644 \"b0\" 200 24400,644",
        ),
    ] {
        assert!(read(pdk, record).is_ok(), "{pdk}: {record}");
    }
}

/// What a word of Magic's reads as: Rust's parse of a float. The cases of
/// the crate `python_float`, which read Python's `float` grammar until
/// proposals/cpython_shaped_helpers.md's step 1, each with its text as it
/// had it and the answer now; every value that both read, the same bits.
#[test]
fn a_word_is_read_as_rust_reads_a_float() {
    let read = |text: &str| readers::float(text).map(f64::to_bits);
    for (text, value) in [
        ("1", 1.0),
        ("+.5", 0.5),
        ("5.", 5.0),
        ("1e400", f64::INFINITY),
        ("-1e400", f64::NEG_INFINITY),
        ("1e-400", 0.0),
        ("InFiNiTy", f64::INFINITY),
        ("-inf", f64::NEG_INFINITY),
        ("0.1", 0.1),
        ("2.2250738585072011e-308", 2.225_073_858_507_201e-308),
    ] {
        assert_eq!(read(text), Ok(value.to_bits()), "{text:?}");
    }
    assert!(readers::float("NaN").is_ok_and(f64::is_nan));
    assert!(readers::float("-nan").is_ok_and(f64::is_nan));
    // What Python's `float` took and Rust's parse refuses: the spaces around
    // a number, Unicode's among them, and an underscore between two digits.
    // No word of Magic's holds one: `words` splits a line at its spaces, and
    // Magic writes no underscore in a number. `python_float` read them as
    // 1.5, -2000.0, 1000.0, 1e50 and 3.0.
    for text in [" 1.5 ", "\t-2e3\n", "1_000", "1e5_0", "\u{2003}3\u{3000}"] {
        assert_eq!(
            readers::float(text),
            Err(net_names::Raised::new(
                "ValueError",
                format!("{} isn't a number", ledare_literals::quoted(text))
            )),
            "{text:?}"
        );
    }
    // What both refuse, each a ValueError of its text, quoted.
    for text in [
        "", " ", ".", "e5", "1e", "1e+", "1.2.3", "_1", "1_", "1__0", "1_.5", "1._5", "0x10",
        "1 2", "- 1", "\u{1c}1", "inf_", "nan1", "infinit", "1d", "１２", "١", "١.٥", "١٫", "١٫٥",
    ] {
        assert_eq!(
            readers::float(text),
            Err(net_names::Raised::new(
                "ValueError",
                format!("{} isn't a number", ledare_literals::quoted(text))
            )),
            "{text:?}"
        );
    }
    assert_eq!(
        readers::float("1.2.3"),
        Err(net_names::Raised::new(
            "ValueError",
            "'1.2.3' isn't a number"
        ))
    );
}

/// Digits past an explicit exponent's bound: Rust's parse bounds the
/// exponent that a number states at 2^16, where `python_float` folded the
/// digits and the point's place into one exponent first and read 1.0 of the
/// first two; no word of Magic's has more than a double's digits. Short of
/// the bound, many digits round as their whole says, as Python's did.
#[test]
fn digits_past_the_exponent_s_bound_are_rusts() {
    let read = |text: &str| readers::float(text).map(f64::to_bits);
    // A digit and 655,360 noughts, of an exponent that undoes them.
    let ones = format!("1{}e-655360", "0".repeat(655_360));
    assert_eq!(read(&ones), Ok(f64::INFINITY.to_bits()));
    // The point inside the digits, of an exponent past the bound.
    let inside = format!("0.{}1e655360", "0".repeat(655_359));
    assert_eq!(read(&inside), Ok(0.0f64.to_bits()));
    let tiny = format!("0.{}1", "0".repeat(400));
    assert_eq!(read(&tiny), Ok(0.0f64.to_bits()));
    assert_eq!(read(&format!("-{tiny}")), Ok((-0.0f64).to_bits()));
    assert_eq!(
        read("1e99999999999999999999999999"),
        Ok(f64::INFINITY.to_bits())
    );
    assert_eq!(read("1e-99999999999999999999999999"), Ok(0.0f64.to_bits()));
    assert_eq!(read("-0e5"), Ok((-0.0f64).to_bits()));
    // Many significant digits, rounded as their whole says.
    let halfway = format!("9007199254740993{}", "0".repeat(1000));
    assert_eq!(
        read(&format!("{halfway}e-1000")),
        Ok(9007199254740992.0f64.to_bits())
    );
    let above = format!("90071992547409930{}1e-1002", "0".repeat(1000));
    assert_eq!(read(&above), Ok(9007199254740994.0f64.to_bits()));
}

#[test]
fn a_fill_square_that_touches_its_conductor_is_refused_on_either_pdk() {
    // On each PDK, of its descriptor's fill alone, no figure of its own: a
    // square of each fill layer that the extraction reads as a conductor,
    // across a drawn shape of that conductor, is refused by the
    // conductor's name; one beside it is kept.
    for name in ["gf180mcuD", "sky130A"] {
        let pdk = descriptor(name);
        let fill = crate::flat::fill_layers(&pdk).expect("the fill's layers");
        assert!(fill.apart, "{name}");
        let drawn: HashMap<&str, (u16, u16)> = (pdk.layout.layers.iter())
            .map(|l| (l.name.as_str(), (l.gds.layer as u16, l.gds.datatype as u16)))
            .collect();
        let layers: Vec<_> = (pdk.verification.fill.layers.iter())
            .filter(|f| !f.extracted_as.is_empty())
            .collect();
        assert!(!layers.is_empty(), "{name}");
        for layer in layers {
            let on = (layer.gds.layer as u16, layer.gds.datatype as u16);
            let conductor = drawn[layer.extracted_as.as_str()];
            let rect = |(l, d): (u16, u16), x0: i32, x1: i32| {
                element(gds::ElementKind::Boundary(gds::Boundary {
                    layer: l,
                    datatype: d,
                    points: [(x0, 0), (x1, 0), (x1, 1000), (x0, 1000), (x0, 0)]
                        .into_iter()
                        .map(|(x, y)| gds::Point { x, y })
                        .collect(),
                }))
            };
            let flat = |wire: i32| {
                let cells = crate::flat_tests::library(vec![(
                    "top",
                    vec![rect(on, 0, 1000), rect(conductor, wire, wire + 500)],
                )]);
                let bytes = cells.write().expect("a GDS's bytes");
                crate::flat::flat(&bytes, "top.gds", false, &HashSet::new(), &fill, None)
            };
            match flat(800) {
                Err(crate::flat::Failure::Touching(words)) => assert!(
                    words.contains(&format!("touches a drawn shape of {},", layer.extracted_as)),
                    "{name} {}: {words}",
                    layer.layer
                ),
                other => panic!("{name} {}: {other:?}", layer.layer),
            }
            flat(1001).unwrap_or_else(|failure| panic!("{name} {}: {failure}", layer.layer));
        }
    }
}
