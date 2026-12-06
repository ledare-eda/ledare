// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the crate `lvs`: the MIM capacitors' sizes that LVS compares
//! itself, on netlists as Magic extracts a cell for LVS and as the
//! reference states it, on each PDK's descriptor (mim_sizes_test.py's,
//! and the reading's corners, their answers mim_sizes.py's); the diodes'
//! sizes in the netlists' units, each line as eda.py wrote it (its answers
//! computed by eda.py's functions); the `LvsConfig` path checks; and the
//! numbers as the Python read them. A tool's run is the crate `eda`'s
//! tests', and the whole on blocks LVS's own tests' and actions'.

use buffa::Message;
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use pdk_rust_proto::ledare::Pdk;

use super::*;

/// The bytes of the file that the variable `variable` names by its
/// rlocation path.
fn built(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the file's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).expect("the file's bytes")
}

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> Pdk {
    Pdk::decode_from_slice(&built(&name.to_uppercase())).expect("the descriptor decodes")
}

/// A PDK's cards' facts, which the build compiled, by its name.
fn simulation(name: &str) -> CardFormat {
    CardFormat::decode_from_slice(&built(&format!(
        "{}_SPICE_CARD_FORMAT",
        name.to_uppercase()
    )))
    .expect("the cards' facts decode")
}

/// A cell of a MIM capacitor 5 um wide and 8 um long of two top plates,
/// turned a quarter, as Magic extracts it for LVS (8 by 5) and as the
/// reference states it unswapped and swapped, of gf180mcuD.
const GF180_EXTRACTED: &str = "\
* NGSPICE file created from cap.ext - technology: gf180mcuD

.subckt cap a b
X0 a b cap_mim_2f0_m4m5_noshield c_width=8u c_length=5u
X1 a b cap_mim_2f0_m4m5_noshield c_width=8u c_length=5u
.ends
";
const GF180_UNSWAPPED: &str = "\
.subckt cap a b
XC1 a b cap_mim_2f0fF c_width=5u c_length=8u m=2
.ends cap
";
const GF180_SWAPPED: &str = "\
.subckt cap a b
XC1 a b cap_mim_2f0fF c_width=8u c_length=5u m=2
.ends cap
";

/// The same of sky130A, its swapped reference's parameters on a line of
/// their own.
const SKY130_EXTRACTED: &str = "\
* NGSPICE file created from cap.ext - technology: sky130A

.subckt cap a b
X0 a b sky130_fd_pr__cap_mim_m3_1 l=5 w=8
X1 a b sky130_fd_pr__cap_mim_m3_1 l=5 w=8
.ends
";
const SKY130_UNSWAPPED: &str = "\
.subckt cap a b
XC1 a b sky130_fd_pr__cap_mim_m3_1 w=5 l=8 m=2 mf=2
.ends cap
";
const SKY130_SWAPPED: &str = "\
.subckt cap a b
XC1 a b sky130_fd_pr__cap_mim_m3_1
+ w=8 l=5 m=2 mf=2
.ends cap
";

/// Each PDK, its MIM cell, and its netlists: extracted, unswapped and
/// swapped.
fn pdks() -> [(&'static str, &'static str, [&'static str; 3]); 2] {
    [
        (
            "gf180mcuD",
            "cap_mim_2f0fF",
            [GF180_EXTRACTED, GF180_UNSWAPPED, GF180_SWAPPED],
        ),
        (
            "sky130A",
            "sky130_fd_pr__cap_mim_m3_1",
            [SKY130_EXTRACTED, SKY130_UNSWAPPED, SKY130_SWAPPED],
        ),
    ]
}

#[test]
fn config_paths_must_be_nonempty_and_relative_to_pdk_root() {
    assert_eq!(
        relative_pdk_path("magicrc", "libs.tech/magic/sky130A.magicrc"),
        Ok("libs.tech/magic/sky130A.magicrc")
    );
    assert_eq!(
        relative_pdk_path("magicrc", ""),
        Err(Raised {
            class: "ValueError",
            words: "LvsConfig.magicrc is empty".to_string(),
        })
    );
    assert_eq!(
        relative_pdk_path("netgen_setup", "/etc/setup.tcl"),
        Err(Raised {
            class: "ValueError",
            words: "LvsConfig.netgen_setup must be relative to PDK_ROOT, not '/etc/setup.tcl'"
                .to_string(),
        })
    );
    assert_eq!(
        relative_pdk_path("magicrc", "../outside.magicrc"),
        Err(Raised {
            class: "ValueError",
            words: "LvsConfig.magicrc must be relative to PDK_ROOT, not '../outside.magicrc'"
                .to_string(),
        })
    );
    assert_eq!(
        relative_pdk_path("netgen_setup", "libs.tech/netgen/../../outside/setup.tcl"),
        Err(Raised {
            class: "ValueError",
            words: "LvsConfig.netgen_setup must be relative to PDK_ROOT, not \
                    'libs.tech/netgen/../../outside/setup.tcl'"
                .to_string(),
        })
    );
}

#[test]
fn a_reference_that_swaps_a_turned_capacitor_matches() {
    for (pdk, _, [extracted, _, swapped]) in pdks() {
        assert_eq!(
            unlike(extracted, swapped, &descriptor(pdk), &simulation(pdk)),
            Ok(vec![]),
            "{pdk}"
        );
    }
}

#[test]
fn one_that_doesnt_is_unlike() {
    for (pdk, cell, [extracted, unswapped, _]) in pdks() {
        assert_eq!(
            unlike(extracted, unswapped, &descriptor(pdk), &simulation(pdk)),
            Ok(vec![format!(
                "cap: its MIM capacitors on a, b are 2 x {cell} 8 by 5 um as extracted, but 2 x \
                 {cell} 5 by 8 um in the schematic"
            )]),
            "{pdk}"
        );
    }
}

#[test]
fn each_capacitor_counts() {
    let one = "\
.subckt cap a b
XC1 a b sky130_fd_pr__cap_mim_m3_1 w=8 l=5 m=1
.ends cap
";
    // One capacitor where Magic extracted two: unlike.
    let found = unlike(
        SKY130_EXTRACTED,
        one,
        &descriptor("sky130A"),
        &simulation("sky130A"),
    )
    .expect("compared");
    assert_eq!(
        found,
        [
            "cap: its MIM capacitors on a, b are 2 x sky130_fd_pr__cap_mim_m3_1 8 by 5 um as \
          extracted, but 1 x sky130_fd_pr__cap_mim_m3_1 8 by 5 um in the schematic"
        ]
    );
}

#[test]
fn capacitors_that_exchange_their_sizes_are_unlike() {
    // Two capacitors on nets of their own, each extracted at the other's
    // size: the subcircuit's sizes are the same, but each capacitor's
    // isn't.
    let cell = "sky130_fd_pr__cap_mim_m3_1";
    let extracted =
        format!(".subckt cap a b c\nX0 a b {cell} l=8 w=5\nX1 a c {cell} l=5 w=8\n.ends\n");
    let reference = format!(
        ".subckt cap a b c\nXC1 a b {cell} w=8 l=5 m=1 mf=1\nXC2 a c {cell} w=5 l=8 m=1 \
         mf=1\n.ends cap\n"
    );
    assert_eq!(
        unlike(
            &extracted,
            &reference,
            &descriptor("sky130A"),
            &simulation("sky130A")
        ),
        Ok(vec![
            format!(
                "cap: its MIM capacitors on a, b are 1 x {cell} 5 by 8 um as extracted, but 1 x \
                 {cell} 8 by 5 um in the schematic"
            ),
            format!(
                "cap: its MIM capacitors on a, c are 1 x {cell} 8 by 5 um as extracted, but 1 x \
                 {cell} 5 by 8 um in the schematic"
            ),
        ])
    );
}

#[test]
fn a_capacitor_on_other_nets_is_unlike() {
    // Magic's on a net that the schematic doesn't name accounts for no
    // capacitor of the schematic's.
    let moved = GF180_EXTRACTED.replace("X1 a b", "X1 a n1");
    assert_eq!(
        unlike(
            &moved,
            GF180_SWAPPED,
            &descriptor("gf180mcuD"),
            &simulation("gf180mcuD")
        ),
        Ok(vec![
            "cap: its MIM capacitors on a, b are 1 x cap_mim_2f0fF 8 by 5 um as extracted, but \
             2 x cap_mim_2f0fF 8 by 5 um in the schematic"
                .to_string(),
            "cap: its MIM capacitors on a, n1 are 1 x cap_mim_2f0fF 8 by 5 um as extracted, but \
             none in the schematic"
                .to_string(),
        ])
    );
}

#[test]
fn a_cell_that_magic_didnt_extract_cant_be_compared() {
    let pdk = descriptor("gf180mcuD");
    let configuration = simulation("gf180mcuD");
    let other = GF180_SWAPPED
        .replace(".subckt cap", ".subckt other")
        .replace(".ends cap", ".ends other");
    assert_eq!(
        unlike(GF180_EXTRACTED, &other, &pdk, &configuration),
        Ok(vec![
            "other: its MIM capacitors, 2 x cap_mim_2f0fF 8 by 5 um on a, b in the schematic, \
             can't be compared: Magic extracted no cell of its name"
                .to_string()
        ])
    );
    // A cell of the layout's that the reference doesn't have, with no
    // capacitor of the schematic's to account for, is no difference.
    let spare = format!("{GF180_EXTRACTED}{}", other.replace("other", "spare"));
    assert_eq!(
        unlike(&spare, GF180_SWAPPED, &pdk, &configuration),
        Ok(vec![])
    );
}

#[test]
fn sizes_and_counts_are_read_as_the_python_read_them() {
    let pdk = descriptor("sky130A");
    let configuration = simulation("sky130A");
    let cell = "sky130_fd_pr__cap_mim_m3_1";
    // A count of nought is no capacitor to compare, but is written; a
    // size that isn't a number is -1 nm; an `m` that isn't one counts one;
    // an int of any size is counted exactly; a parameter's name in any
    // case; a card outside a subcircuit, and one of another cell, count
    // nothing.
    let extracted = format!(
        "X9 a b {cell} w=1 l=1\n.subckt cap a b\nX0 a b {cell} w=8 l=5 m=0\nX1 a b {cell} w=x \
         l=5 m=y\nX2 a b other w=1 l=1\n.ends\n"
    );
    let reference = format!(
        ".subckt cap a b\nXC1 a b {cell} W=x L=5\nXC2 a b {cell} w=8 l=5 m=1e+30\n.ends cap\n"
    );
    assert_eq!(
        unlike(&extracted, &reference, &pdk, &configuration),
        Ok(vec![format!(
            "cap: its MIM capacitors on a, b are 1 x {cell} -0.001 by 5 um, 0 x {cell} 8 by 5 um \
             as extracted, but 1 x {cell} -0.001 by 5 um, 1000000000000000019884624838656 x \
             {cell} 8 by 5 um in the schematic"
        )])
    );
    // Half a nm, rounded to even.
    let halves = format!(".subckt cap a b\nX0 a b {cell} w=0.0005 l=0.0015\n.ends\n");
    let stated = format!(".subckt cap a b\nXC1 a b {cell} w=0.001 l=0.001\n.ends\n");
    assert_eq!(
        unlike(&halves, &stated, &pdk, &configuration),
        Ok(vec![format!(
            "cap: its MIM capacitors on a, b are 1 x {cell} 0 by 0.002 um as extracted, but 1 x \
             {cell} 0.001 by 0.001 um in the schematic"
        )])
    );
    // A count of nought alone is none to compare with none.
    let nought = format!(".subckt cap a b\nX0 a b {cell} w=8 l=5 m=0\n.ends\n");
    let other = format!(".subckt cap a b\nXC1 a c {cell} w=8 l=5 m=0\n.ends\n");
    assert_eq!(unlike(&nought, &other, &pdk, &configuration), Ok(vec![]));
    // An X card of parameters alone is Python's IndexError.
    assert_eq!(
        unlike(".subckt cap\nx=1\n.ends\n", "", &pdk, &configuration),
        Err(Raised {
            class: "IndexError",
            words: "list index out of range".to_string(),
        })
    );
}

/// sky130A's descriptor, whose diodes Magic extracts at 1e12 times their
/// area and 1e6 times their perimeter.
fn diodes() -> Pdk {
    descriptor("sky130A")
}

#[test]
fn a_diodes_sizes_are_made_the_netlists_units_as_eda_py_made_them() {
    // Each line's answer is eda.py's `in_netlist_units`'s.
    let given = "* comment area=1 perim=2\n\
                 X0 a b sky130_fd_pr__diode_pw2nd_05v5 area=2.5e+11p perim=2.1e+06u\n\
                 x1 a b SKY130_fd_pr__diode_pw2nd_05v5 AREA=1e12 Perim=3M\n\
                 X2 a b sky130_fd_pr__nfet_01v8 area=1 perim=2\n\
                 D3 a b sky130_fd_pr__diode_pd2nw_05v5 area=4 perim=8\n\
                 X4\ta  b sky130_fd_pr__diode_pw2nd_05v5\tarea=1e12  perim=1e6 \r\n\
                 X5 a b sky130_fd_pr__diode_pw2nd_05v5 area=1e12 perim=1e6 junk=x=2\n\
                 X6 a b sky130_fd_pr__diode_pw2nd_05v5 area=1.5e12\n\
                 X7 a b sky130_fd_pr__diode_pw2nd_05v5 area=1e12 area=2e12 perim=7u=1e6\n\
                 M8 a b sky130_fd_pr__diode_pw2nd_05v5 area=1 perim=1\n\
                 X9 a b sky130_fd_pr__diode_pw2nd_05v5 area=3 perim=0.1 =5 x= ";
    let expected = "* comment area=1 perim=2\n\
                    X0 a b sky130_fd_pr__diode_pw2nd_05v5 area=2.5e-13 \
                    perim=2.1000000000000002e-06\n\
                    x1 a b SKY130_fd_pr__diode_pw2nd_05v5 AREA=1.0 Perim=3e-09\n\
                    X2 a b sky130_fd_pr__nfet_01v8 area=1 perim=2\n\
                    D3 a b sky130_fd_pr__diode_pd2nw_05v5 area=4e-12 perim=8e-06\n\
                    X4\ta  b sky130_fd_pr__diode_pw2nd_05v5\tarea=1.0  perim=1.0 \r\n\
                    X5 a b sky130_fd_pr__diode_pw2nd_05v5 area=1.0 perim=1.0 junk=x=2\n\
                    X6 a b sky130_fd_pr__diode_pw2nd_05v5 area=1.5e12\n\
                    X7 a b sky130_fd_pr__diode_pw2nd_05v5 area=1e12 area=2e12 perim=7u=1e6\n\
                    M8 a b sky130_fd_pr__diode_pw2nd_05v5 area=1 perim=1\n\
                    X9 a b sky130_fd_pr__diode_pw2nd_05v5 area=3e-12 \
                    perim=1.0000000000000001e-07 =5 x= ";
    assert_eq!(in_netlist_units(given, &diodes()), Ok(expected.to_string()));
}

#[test]
fn sky130s_factors_are_divided_out() {
    // Magic's 1e12 and 1e6; another device is as it was (eda_test.py's).
    let spice = "X0 vss g sky130_fd_pr__diode_pw2nd_05v5 perim=4e+06 area=1e+12\n\
                 X1 a b c d sky130_fd_pr__nfet_01v8 w=1 l=0.15\n";
    assert_eq!(
        in_netlist_units(spice, &diodes()),
        Ok(
            "X0 vss g sky130_fd_pr__diode_pw2nd_05v5 perim=4.0 area=1.0\n\
            X1 a b c d sky130_fd_pr__nfet_01v8 w=1 l=0.15\n"
                .to_string()
        )
    );
}

#[test]
fn a_pdk_whose_diodes_magic_extracts_as_they_are_leaves_the_netlist() {
    // GF180MCU's diodes have no factors, so a 1 by 1 um diode, which Magic
    // writes as 4u and 1p, is left as it is, as is any word.
    for text in [
        "D0 vss g diode_nd2ps_03v3 pj=4u area=1p\n",
        "X0 a b diode_nd2ps_03v3 area=1e12 pj=junk\r\n",
    ] {
        assert_eq!(
            in_netlist_units(text, &descriptor("gf180mcuD")),
            Ok(text.to_string())
        );
    }
}

#[test]
fn a_diodes_value_that_isnt_a_number_is_a_value_error() {
    let refused = |text: &str| in_netlist_units(text, &diodes());
    assert_eq!(
        refused("X a b sky130_fd_pr__diode_pw2nd_05v5 area=abc perim=1"),
        Err(Raised {
            class: "ValueError",
            words: "'abc' isn't a number".to_string(),
        })
    );
    assert_eq!(
        refused("X a b sky130_fd_pr__diode_pw2nd_05v5 w=u area=1 perim=1"),
        Err(Raised {
            class: "ValueError",
            words: "'' isn't a number".to_string(),
        })
    );
    let mut pdk = diodes();
    let spice = pdk.diode_classes[0].spice.get_or_insert_default();
    spice.extracted_area_factor = 0;
    spice.extracted_perimeter_factor = 2;
    assert_eq!(
        in_netlist_units("X a b sky130_fd_pr__diode_pw2nd_05v5 area=1 perim=2", &pdk),
        Err(Raised {
            class: "ZeroDivisionError",
            words: "float division by zero".to_string(),
        })
    );
}

#[test]
fn a_lines_parts_are_pythons() {
    assert_eq!(
        lines_kept("a\r\nb\rc\u{2028}d\x0ce"),
        ["a\r\n", "b\r", "c\u{2028}", "d\x0c", "e"]
    );
    assert_eq!(lines_kept("a\n"), ["a\n"]);
    assert_eq!(parameter("a=b=c"), Some(("a=b", "c")));
    assert_eq!(parameter("a=="), Some(("a", "=")));
    assert_eq!(parameter("=a"), None);
    assert_eq!(parameter("a="), None);
    assert_eq!(parameter("é=1"), Some(("é", "1")));
    assert_eq!(magic_number("2u"), Ok(2.0 * 1e-6));
    assert_eq!(magic_number("2M"), Ok(2.0 * 1e-3));
    // A number as Rust reads a float, with no underscore, which Magic
    // writes in none, where Python's `float` read 10.0.
    assert_eq!(
        magic_number("1_0"),
        Err(Raised {
            class: "ValueError",
            words: "'1_0' isn't a number".to_string(),
        })
    );
}

#[test]
fn a_gds_is_hashed_as_its_bytes() {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let gds = root.join("hashed.gds");
    std::fs::write(&gds, b"abc").unwrap();
    assert_eq!(
        gds_sha256(&gds),
        Ok("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string())
    );
    let missing = root.join("missing.gds");
    assert_eq!(
        gds_sha256(&missing),
        Err(Raised {
            class: "FileNotFoundError",
            words: format!(
                "{}: No such file or directory (os error 2)",
                missing.display()
            ),
        })
    );
}
