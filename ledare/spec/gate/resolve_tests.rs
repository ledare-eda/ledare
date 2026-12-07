// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The gate's resolver on each case that proposals/done/pdk_packages.md's
//! "Ledare's names" and "Step 6's gate" list, and on every vector that the
//! pinned ngspice saves of a synthetic deck with `.options savecurrents_bsim4`,
//! its models written in the test.

use std::collections::BTreeSet;
use std::process::Command;

use pool_gate_resolve::{Card, Cells, Deck, Identity, Role, card_ids, is_name, unit};

use crate::tests::TestDir;

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

fn identity(quantity: &str, path: &[&str]) -> Identity {
    Identity {
        quantity: quantity.to_string(),
        path: names(path),
    }
}

/// The cells of the tests' PDKs: sky130A's MOSFETs, poly resistor and diode,
/// and gf180mcuD's MOSFET, as their cell devices and descriptors give them.
fn cells() -> Cells {
    let mut cells = Cells::default();
    for (cell, devices, class) in [
        (
            "sky130_fd_pr__nfet_01v8",
            &["msky130_fd_pr__nfet_01v8"][..],
            "mosfet",
        ),
        (
            "sky130_fd_pr__pfet_01v8",
            &["msky130_fd_pr__pfet_01v8"][..],
            "mosfet",
        ),
        (
            "sky130_fd_pr__res_high_po_0p35",
            &["brend", "brhrpoly_0p35", "c1", "c2"][..],
            "resistor",
        ),
        ("sky130_fd_pr__diode_pw2nd_05v5", &["d0"][..], "diode"),
        ("nfet_03v3", &["m0"][..], "mosfet"),
    ] {
        cells.add_devices(cell, &names(devices)).expect("devices");
        cells.add_class(cell, class).expect("class");
    }
    cells.add_class("diode_nd2ps_03v3", "diode").expect("class");
    cells
}

#[test]
fn a_card_is_its_name_without_its_letter_unless_a_neighbour_gives_the_same() {
    // A schematic's instances, sources and devices keep their names.
    assert_eq!(
        card_ids(&["XDUT", "VVDD", "CCL", "VVIN", "XX1", "XX2"]),
        names(&["DUT", "VDD", "CL", "VIN", "X1", "X2"])
    );
    // gf180mcuD writes the diode D1 `DD1`, beside the instance DD1, `XDD1`.
    assert_eq!(card_ids(&["XDD1", "DD1"]), names(&["XDD1", "D1"]));
    // sky130A writes the diode D1 `XD1`, which leaves the instance `DD1`.
    assert_eq!(card_ids(&["XDD1", "XD1"]), names(&["DD1", "D1"]));
    // Cards that their letters alone tell apart keep their names.
    assert_eq!(card_ids(&["Ckeep", "Rkeep"]), names(&["Ckeep", "Rkeep"]));
    assert_eq!(card_ids(&["X0", "C0", "R0"]), names(&["X0", "C0", "R0"]));
    assert_eq!(
        card_ids(&["VX0_gradient", "RX0_gradient", "X0"]),
        names(&["VX0_gradient", "RX0_gradient", "X0"])
    );
    // Case folded: `A` of `XA` is `a` of `Ra`.
    assert_eq!(card_ids(&["XA", "Ra"]), names(&["XA", "Ra"]));
    // A name without its letter that is another card's whole name.
    assert_eq!(card_ids(&["XR1", "R1"]), names(&["XR1", "R1"]));
    // A name without its letter that is no name of Ledare's.
    assert_eq!(card_ids(&["X", "R1.2", "VA"]), names(&["X", "R1.2", "A"]));
    assert!(is_name("_a1") && !is_name("1a") && !is_name("") && !is_name("a.b"));
}

/// A deck of a block under test, `XDUT`, of two inverters and a load, an
/// extracted block, `XEXT`, whose node `XX1.mid` is one name, a testbench's
/// own net `DUT.mid`, and a net `onoise_total`.
const DECK: &str = "* ledare testbench testbench_0123456789ab
.options klu
.include \"@LEDARE_MODELS@/lib.spice\"

.subckt inv a y vdd vss
XMN y a vss vss sky130_fd_pr__nfet_01v8 w=1 l=0.15
XMP y a vdd vdd sky130_fd_pr__pfet_01v8 w=2 l=0.15
Rint y inner 1
.ends inv
.subckt blk a y vdd vss
XX1 a mid vdd vss inv
XX2 mid y vdd vss inv
Rload y vss 1k
XR1 y vss vss sky130_fd_pr__res_high_po_0p35 l=3.5
XDD1 mid vdd vss inv
XD1 vss mid sky130_fd_pr__diode_pw2nd_05v5 area=1
.ends blk
.subckt blk_extracted a y vdd vss
X0 y.t0 a.t1 vss.t0 vss.t1 sky130_fd_pr__nfet_01v8 w=1 l=0.15
C0 XX1.mid vss 1f
R0 XX1.mid y.t0 10
R1 y.t0 y 0.5
+ tc1=0
.ends
* testbench
XDUT in out vdd 0 blk
XEXT in out2 vdd 0 blk_extracted
CCL out 0 1e-12
RTOP DUT.mid 0 1k
RNOISE onoise_total 0 1k
VVDD vdd 0 DC 1.8
VVIN in 0 DC 0.9 AC 1.0 0.0 PULSE(0 1.8 1n 1n 1n 5n 10n)
.control
save v(in) v(out)
destroy all
op
write @LEDARE_OUTPUT@/0_0.raw all
.endc
.end
";

fn resolved(deck: &Deck, role: Role, name: &str) -> Identity {
    deck.vector(&cells(), role, name)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .identity
}

#[test]
fn a_node_is_found_by_the_instances_that_hold_it() {
    let deck = Deck::parse(DECK).expect("the deck");
    // The testbench's own net `DUT.mid` and the net `mid` inside `DUT`.
    assert_eq!(
        resolved(&deck, Role::Op, "v(dut.mid)"),
        identity("voltage", &["DUT.mid"])
    );
    assert_eq!(
        resolved(&deck, Role::Op, "v(xdut.mid)"),
        identity("voltage", &["DUT", "mid"])
    );
    // A net of a nested instance, spelled as the deck spells it.
    assert_eq!(
        resolved(&deck, Role::Op, "v(xdut.xx1.inner)"),
        identity("voltage", &["DUT", "X1", "inner"])
    );
    // An extracted block's node is one component, the body's name of it.
    assert_eq!(
        resolved(&deck, Role::Capture, "v(xext.xx1.mid)"),
        identity("voltage", &["EXT", "XX1.mid"])
    );
    // The instance DD1 beside the diode D1 on sky130A, `XD1`: `DD1`.
    assert_eq!(
        resolved(&deck, Role::Op, "v(xdut.xdd1.inner)"),
        identity("voltage", &["DUT", "DD1", "inner"])
    );
    // A testbench's voltage source's current.
    assert_eq!(
        resolved(&deck, Role::Op, "i(vvdd)"),
        identity("current", &["VDD"])
    );
    assert_eq!(
        deck.vector(&cells(), Role::Op, "v(nowhere)").unwrap_err(),
        "v(nowhere): no node of the deck"
    );
}

#[test]
fn a_node_that_two_paths_name_is_refused() {
    // A top-level net `xdut.mid`, which ngspice takes for `mid` of `XDUT`.
    let deck =
        Deck::parse("* t\n.subckt s a\nR1 a mid 1\n.ends\nXDUT n s\nR2 xdut.mid 0 1\n.end\n")
            .expect("the deck");
    let refused = deck.vector(&cells(), Role::Op, "v(xdut.mid)").unwrap_err();
    assert!(refused.contains("2 nodes of the deck"), "{refused}");
}

#[test]
fn a_neighbours_letter_decides_a_card_on_gf180mcud() {
    // gf180mcuD writes the diode D1 as a model's `DD1`, so that the instance
    // DD1 keeps its whole name, `XDD1`, and the diode is `D1`.
    let deck = Deck::parse(
        "* t\n.subckt inv a y vdd vss\nXMN y a vss vss nfet_03v3 w=1u l=1u\nRint y inner 1\n.ends\n\
         .subckt blk a vdd vss\nXDD1 a mid vdd vss inv\nDD1 vss mid diode_nd2ps_03v3 area=1p\n.ends\n\
         XDUT in vdd 0 blk\n.end\n",
    )
    .expect("the deck");
    assert_eq!(
        resolved(&deck, Role::Op, "v(xdut.xdd1.inner)"),
        identity("voltage", &["DUT", "XDD1", "inner"])
    );
    assert_eq!(
        deck.device(&cells(), "d.xdut.dd1").expect("the diode"),
        Card {
            card: names(&["DUT", "D1"]),
            piece: String::new(),
            device_class: "diode",
        }
    );
    assert_eq!(
        deck.device(&cells(), "m.xdut.xdd1.xmn.m0")
            .expect("the MOSFET"),
        Card {
            card: names(&["DUT", "XDD1", "MN"]),
            piece: String::new(),
            device_class: "mosfet",
        }
    );
}

#[test]
fn onoise_total_is_a_net_or_the_total_by_its_plots_role() {
    let deck = Deck::parse(DECK).expect("the deck");
    // In `DECK`, no `noise` runs: ngspice-47 writes top-level `onoise_total`
    // bare in `op` and `capture`, and never wrapped as `v(onoise_total)`.
    assert_eq!(
        resolved(&deck, Role::Op, "onoise_total"),
        identity("voltage", &["onoise_total"])
    );
    assert!(
        deck.vector(&cells(), Role::Op, "v(onoise_total)").is_err(),
        "wrapped v(onoise_total) must be refused before noise2"
    );
    assert_eq!(
        resolved(&deck, Role::Capture, "onoise_total"),
        identity("voltage", &["onoise_total"])
    );
    assert!(
        deck.vector(&cells(), Role::Capture, "v(onoise_total)")
            .is_err(),
        "wrapped v(onoise_total) must be refused in capture before noise2"
    );
    assert_eq!(
        resolved(&deck, Role::NoiseTotals, "v(onoise_total)"),
        identity("output_noise_total", &[])
    );
    assert!(
        deck.vector(&cells(), Role::NoiseTotals, "onoise_total")
            .is_err(),
        "bare onoise_total must be refused in noise_totals"
    );
    assert_eq!(
        resolved(&deck, Role::NoiseTotals, "v(inoise_total)"),
        identity("input_noise_total", &[])
    );
    let mosfet = "onoise_total.m.xdut.xx1.xmn.msky130_fd_pr__nfet_01v8";
    assert_eq!(
        resolved(&deck, Role::NoiseTotals, &format!("v({mosfet})")),
        identity("noise_total", &["DUT", "X1", "MN"])
    );
    assert_eq!(
        resolved(&deck, Role::NoiseTotals, &format!("v({mosfet}.id)")),
        identity("thermal_noise_total", &["DUT", "X1", "MN"])
    );
    assert_eq!(
        resolved(&deck, Role::NoiseTotals, &format!("v({mosfet}.1overf)")),
        identity("flicker_noise_total", &["DUT", "X1", "MN"])
    );
    assert_eq!(
        resolved(&deck, Role::NoiseTotals, "v(onoise_total_r.xdut.rload)"),
        identity("noise_total", &["DUT", "load"])
    );

    // Deck with `op` before `deck.rs`'s `noise` form (positive span `dec ... 1`
    // and all four spectrum+total vectors saved) and capture (`0_op.raw`) after
    // `noise`: bare is accepted ONLY before `noise`, wrapped ONLY after it;
    // subcircuit `xdut.onoise_total` is always wrapped.
    let before_and_capture = Deck::parse(
        "* t\n.subckt s a\nR1 a onoise_total 1k\nR2 onoise_total 0 1k\n.ends\n\
         XDUT in s\nVVIN in 0 DC 1 AC 1\nRTOP in onoise_total 1k\nRBOT onoise_total 0 1k\n\
         .control\n\
         save v(in) v(onoise_total) v(xdut.onoise_total) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
         op\nwrite 0_0.raw all\n\
         noise v(onoise_total) VVIN dec 2 1k 10k 1\nwrite 0_1_noise.raw all\n\
         set ledare_status = $sim_status\n\
         op\nwrite 0_op.raw all\n\
         set sim_status = $ledare_status\n\
         .endc\n.end\n",
    )
    .expect("before_and_capture");
    assert_eq!(
        resolved(&before_and_capture, Role::Op, "onoise_total"),
        identity("voltage", &["onoise_total"])
    );
    assert!(
        before_and_capture
            .vector(&cells(), Role::Op, "v(onoise_total)")
            .is_err()
    );
    assert_eq!(
        resolved(&before_and_capture, Role::Capture, "v(onoise_total)"),
        identity("voltage", &["onoise_total"])
    );
    assert!(
        before_and_capture
            .vector(&cells(), Role::Capture, "onoise_total")
            .is_err()
    );
    assert_eq!(
        resolved(&before_and_capture, Role::Op, "v(xdut.onoise_total)"),
        identity("voltage", &["DUT", "onoise_total"])
    );
    assert_eq!(
        resolved(&before_and_capture, Role::Capture, "v(xdut.onoise_total)"),
        identity("voltage", &["DUT", "onoise_total"])
    );

    // Deck where `op` runs BOTH before and after `deck.rs`'s `noise` analysis:
    // neither spelling is valid for a single `Role::Op` table.
    let spanning = Deck::parse(
        "* t\nVVIN in 0 DC 1 AC 1\nRTOP in onoise_total 1k\nRBOT onoise_total 0 1k\n\
         .control\n\
         save v(in) v(onoise_total) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
         op\nnoise v(onoise_total) VVIN dec 2 1k 10k 1\nop\n.endc\n.end\n",
    )
    .expect("spanning");
    assert!(spanning.vector(&cells(), Role::Op, "onoise_total").is_err());
    assert!(
        spanning
            .vector(&cells(), Role::Op, "v(onoise_total)")
            .is_err()
    );

    // Decks whose `noise` analysis is outside `deck.rs`'s form (e.g. `lin`,
    // zero span `start == stop`, missing `pts_per_summary=1`, or `save` missing
    // any of the four spectrum+total vectors): top-level `onoise*`/`inoise*`
    // nets are refused in both bare and wrapped forms while ordinary nets keep
    // resolving.
    for (label, control) in [
        (
            "lin_single_point",
            "save v(in) v(onoise_total) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
             noise v(onoise_total) VVIN lin 1 1k 1k 1\nop\n",
        ),
        (
            "dec_zero_span",
            "save v(in) v(onoise_total) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
             noise v(onoise_total) VVIN dec 2 1k 1k 1\nop\n",
        ),
        (
            "missing_summary_flag",
            "save v(in) v(onoise_total) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
             noise v(onoise_total) VVIN dec 2 1k 10k\nop\n",
        ),
        (
            "missing_noise_saves",
            "save v(in) v(onoise_total) onoise_spectrum\n\
             noise v(onoise_total) VVIN dec 2 1k 10k 1\nop\n",
        ),
    ] {
        let other = Deck::parse(&format!(
            "* t\nVVIN in 0 DC 1 AC 1\nRTOP in onoise_total 1k\nRBOT onoise_total 0 1k\n\
             .control\n{control}.endc\n.end\n"
        ))
        .expect(label);
        assert_eq!(
            resolved(&other, Role::Op, "v(in)"),
            identity("voltage", &["in"]),
            "{label}: ordinary net v(in) should still resolve"
        );
        assert!(
            other.vector(&cells(), Role::Op, "onoise_total").is_err(),
            "{label}: bare onoise_total must be refused for non-deck.rs noise"
        );
        assert!(
            other.vector(&cells(), Role::Op, "v(onoise_total)").is_err(),
            "{label}: wrapped v(onoise_total) must be refused for non-deck.rs noise"
        );
    }
    // A noise analysis's spectra, and an analysis's own vectors.
    let spectrum = deck
        .vector(&cells(), Role::Noise, "onoise_spectrum")
        .expect("the spectrum");
    assert_eq!(spectrum.identity, identity("output_noise_spectrum", &[]));
    assert_eq!(
        (spectrum.kind, unit(spectrum.kind)),
        ("voltage_density", "V/Hz^(1/2)")
    );
    assert_eq!(
        resolved(&deck, Role::Noise, "inoise_spectrum"),
        identity("input_noise_spectrum", &[])
    );
    assert_eq!(
        resolved(&deck, Role::Ac, "frequency"),
        identity("frequency", &[])
    );
    assert_eq!(resolved(&deck, Role::Tran, "time"), identity("time", &[]));
    let sweep = deck
        .vector(&cells(), Role::Dc, "v(v-sweep)")
        .expect("the sweep");
    assert_eq!(
        (sweep.identity, sweep.kind),
        (identity("sweep", &[]), "voltage")
    );
    assert_eq!(
        resolved(&deck, Role::Capture, "no_operating_point"),
        identity("no_operating_point", &[])
    );
    // `onoise_spectrum` names no spectrum outside a noise analysis.
    assert!(deck.vector(&cells(), Role::Op, "onoise_spectrum").is_err());
}

#[test]
fn a_device_is_its_card_and_the_cells_device_where_it_builds_several() {
    let deck = Deck::parse(DECK).expect("the deck");
    let card = |name: &str| {
        deck.device(&cells(), name)
            .unwrap_or_else(|e| panic!("{e}"))
    };
    // A MOSFET's cell builds one device: the card is the device.
    assert_eq!(
        card("m.xdut.xx2.xmp.msky130_fd_pr__pfet_01v8"),
        Card {
            card: names(&["DUT", "X2", "MP"]),
            piece: String::new(),
            device_class: "mosfet",
        }
    );
    // The poly resistor's cell builds several: each is a piece of one card.
    assert_eq!(
        card("b.xdut.xr1.brend"),
        Card {
            card: names(&["DUT", "R1"]),
            piece: "brend".to_string(),
            device_class: "resistor",
        }
    );
    assert_eq!(card("c.xdut.xr1.c2").path(), names(&["DUT", "R1", "c2"]));
    // An extracted block's card keeps its name, and a source is its card.
    assert_eq!(
        card("m.xext.x0.msky130_fd_pr__nfet_01v8").card,
        names(&["EXT", "X0"])
    );
    assert_eq!(card("vvdd").card, names(&["VDD"]));
    assert_eq!(card("vvdd").device_class, "source");
    assert_eq!(card("rtop").device_class, "resistor");
    let refused = deck.device(&cells(), "m.xdut.xx1.xmn.m9").unwrap_err();
    assert!(refused.contains("builds no device m9"), "{refused}");
    let refused = deck.device(&cells(), "m.xdut.xm7.m0").unwrap_err();
    assert!(refused.contains("no instance xm7"), "{refused}");
}

#[test]
fn the_currents_that_savecurrents_adds_are_read_by_their_form() {
    let deck = Deck::parse(DECK).expect("the deck");
    assert_eq!(
        resolved(
            &deck,
            Role::Tran,
            "i(@m.xdut.xx1.xmn.msky130_fd_pr__nfet_01v8[id])"
        ),
        identity("channel_current", &["DUT", "X1", "MN"])
    );
    assert_eq!(
        resolved(
            &deck,
            Role::Tran,
            "i(@m.xdut.xx1.xmn.msky130_fd_pr__nfet_01v8[igidl])"
        ),
        identity("saved_igidl", &["DUT", "X1", "MN"])
    );
    assert_eq!(
        resolved(&deck, Role::Op, "i(@ccl[i])"),
        identity("saved_i", &["CL"])
    );
    assert!(deck.vector(&cells(), Role::Op, "i(@ccl[I-x])").is_err());
}

#[test]
fn a_deck_is_read_without_its_title_comments_and_control_section() {
    let deck = Deck::parse(
        "XTITLE is no card\n* a comment\n.param a=1\nR1 a b 1 $ end comment\n\
         .control\nR9 nowhere 0 1\n.endc\n.end\n",
    )
    .expect("the deck");
    assert_eq!(
        resolved(&deck, Role::Op, "v(a)"),
        identity("voltage", &["a"])
    );
    assert!(deck.vector(&cells(), Role::Op, "v(nowhere)").is_err());
    assert!(deck.device(&cells(), "xtitle").is_err());
    assert!(Deck::parse("* t\n.subckt s a\nR1 a 0 1\n").is_err());
    assert!(Deck::parse("* t\nA1 a b model\n").is_err());
}

#[test]
fn a_subcircuits_ports_and_ground_are_no_nodes_of_its_own() {
    // ngspice names a port's node as the subcircuit's parent does, so that
    // `v(xdut.a)` is the top level's own net `XDUT.a`, never the port `a`
    // of `XDUT`; and ground is one node, `0`, nowhere `xdut.0`.
    let deck = Deck::parse(
        "* t\n.subckt s a b\nR1 a b 1\nR2 b mid 1\nR3 mid 0 1\n.ends\nXDUT n1 0 s\nRTOP XDUT.a 0 1\n.end\n",
    )
    .expect("the deck");
    assert_eq!(
        resolved(&deck, Role::Op, "v(xdut.a)"),
        identity("voltage", &["XDUT.a"])
    );
    assert_eq!(
        resolved(&deck, Role::Op, "v(xdut.mid)"),
        identity("voltage", &["DUT", "mid"])
    );
    for refused in ["v(xdut.0)", "v(xdut.b)"] {
        assert_eq!(
            deck.vector(&cells(), Role::Op, refused).unwrap_err(),
            format!("{refused}: no node of the deck")
        );
    }
}

#[test]
fn names_fold_in_ascii_alone() {
    // A card whose letter or rest isn't ASCII keeps its whole name.
    assert_eq!(card_ids(&["XΩ1", "Ωa", "RA"]), names(&["XΩ1", "Ωa", "A"]));
    // ASCII case folds, as ngspice folds it.
    assert_eq!(card_ids(&["XAb", "Rab"]), names(&["XAb", "Rab"]));
}

#[test]
fn a_cells_pieces_keep_their_cell_devices_spelling() {
    let mut spelled = Cells::default();
    spelled
        .add_devices("rcell", &names(&["BRend", "C1"]))
        .expect("devices");
    spelled.add_class("rcell", "resistor").expect("class");
    let deck = Deck::parse("* t\nXR1 a b rcell\n.end\n").expect("the deck");
    let card = deck.device(&spelled, "b.xr1.brend").expect("the piece");
    assert_eq!(card.piece, "BRend");
    // Two PDKs that give one cell other devices are refused.
    assert!(
        spelled
            .add_devices("RCELL", &names(&["brend", "c1"]))
            .is_err()
    );
}

#[test]
fn a_channel_current_is_a_mosfets_own_id() {
    // A cell of the class of MOSFETs whose device isn't one, by its letter,
    // has no channel current: its `id` is saved as any other word.
    let mut odd = Cells::default();
    odd.add_devices("mcell", &names(&["b0"])).expect("devices");
    odd.add_class("mcell", "mosfet").expect("class");
    let deck = Deck::parse("* t\nXW1 a b mcell\nCC1 a 0 1p\n.end\n").expect("the deck");
    let found = |name: &str| deck.vector(&odd, Role::Op, name).expect(name).identity;
    assert_eq!(found("i(@b.xw1.b0[id])"), identity("saved_id", &["W1"]));
    assert_eq!(found("i(@cc1[id])"), identity("saved_id", &["C1"]));
}

/// The cells of the synthetic library that the ngspice test writes: a MOSFET
/// cell of one device and a resistor cell of two.
fn synthetic_cells() -> Cells {
    let mut cells = Cells::default();
    cells
        .add_devices("ncell", &names(&["m0"]))
        .expect("devices");
    cells.add_class("ncell", "mosfet").expect("class");
    cells
        .add_devices("rcell", &names(&["r1", "r2"]))
        .expect("devices");
    cells.add_class("rcell", "resistor").expect("class");
    cells
}

/// Each plot's vectors, by its name and its vectors' names, of an ASCII raw
/// file.
fn raw_plots(text: &str) -> Vec<(String, Vec<String>)> {
    let mut plots = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if let Some(name) = line.strip_prefix("Plotname: ") {
            plots.push((name.to_string(), Vec::new()));
        } else if line.starts_with("Variables:") {
            for row in lines.by_ref() {
                if row.starts_with("Values:") {
                    break;
                }
                let words: Vec<&str> = row.split_whitespace().collect();
                if let (Some(plot), Some(name)) = (plots.last_mut(), words.get(1)) {
                    plot.1.push((*name).to_string());
                }
            }
        }
    }
    plots
}

#[test]
fn the_pinned_ngspice_saves_no_vector_that_the_resolver_cant_name() {
    let runfiles = runfiles::find_runfiles_dir().expect("the runfiles");
    let runfiles = std::env::current_dir().expect("a directory").join(runfiles);
    let ngspice = runfiles.join(env!("NGSPICE_RLOCATION"));
    let temporary = TestDir::new("resolve-ngspice");
    let directory = temporary.path().to_path_buf();
    // Synthetic models and cells, of the test's own words: no PDK's text.
    std::fs::write(
        directory.join("cells.lib"),
        ".model nmod nmos level=14 version=4.5\n.model pmod pmos level=14 version=4.5\n\
         .model dmod d\n.subckt ncell d g s b\nm0 d g s b nmod w=1u l=1u\n.ends\n\
         .subckt rcell a b\nr1 a m 1k\nr2 m b 1k\n.ends\n",
    )
    .expect("the library");
    let deck = format!(
        "* ledare testbench synthetic\n.include \"{}\"\n\
         .subckt blk a y vdd vss\nRSW#control SW#control 0 1.0 noisy=0\n\
         GSW#control 0 SW#control a vss 1.0\nXM1 y a vss vss ncell\nMM2 y a vdd vdd pmod w=2u l=1u\n\
         XR1 y vss rcell\nRload y mid 10k\nRmid mid vss 1k\nCload y vss 1p\nDclamp vss y dmod\n\
         BSW y sw_mid I = v(y,sw_mid) * exp(-27.631021116 + (27.631021116 - 6.907755279) * min(max(0.5 + (v(SW#control) - 0.5) / 0.1, 0), 1) * min(max(0.5 + (v(SW#control) - 0.5) / 0.1, 0), 1) * (3 - 2 * min(max(0.5 + (v(SW#control) - 0.5) / 0.1, 0), 1)))\n\
         Rsw_mid sw_mid vss 1k\n.ends blk\n\
         RS1#control S1#control 0 1.0 noisy=0\nGS1#control 0 S1#control in 0 1.0\n\
         XDUT in out vdd 0 blk\nCCL out 0 1p\nRRL out 0 100k\nLL1 out l1 1n\nRL1 l1 0 1k\n\
         BS1 out sw_out I = v(out,sw_out) * exp(-27.631021116 + (27.631021116 - 6.907755279) * min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1) * min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1) * (3 - 2 * min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1)))\n\
         RSW sw_out 0 1k\n\
         EAMP e1 0 in 0 1\nRE1 e1 0 1k\nGGM g1 0 in 0 1m\nRG1 g1 0 1k\n\
         VVDD vdd 0 DC 1.8\nVVIN in 0 DC 0.9 PULSE(0 1.8 1n 1n 1n 5n 10n)\nIIB 0 out DC 1u\n\
         .options savecurrents_bsim4\n.control\nset filetype=ascii\n\
         save v(in) v(out) v(sw_out) v(xDUT.mid) v(xDUT.sw_mid) i(VVDD) i(VVIN)\n\
         op\nwrite {dir}/op.raw all\ntran 1n 20n\nwrite {dir}/tran.raw all\n.endc\n.end\n",
        directory.join("cells.lib").display(),
        dir = directory.display(),
    );
    std::fs::write(directory.join("deck.cir"), &deck).expect("the deck");
    let ran = Command::new(&ngspice)
        .arg("-b")
        .arg("deck.cir")
        .current_dir(&directory)
        .env("RUNFILES_DIR", &runfiles)
        .env("HOME", &directory)
        .output()
        .expect("ngspice runs");
    assert!(
        ran.status.success(),
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let parsed = Deck::parse(&deck).expect("the deck");
    let cells = synthetic_cells();
    let mut found: BTreeSet<Identity> = BTreeSet::new();
    let mut count = 0usize;
    for (file, role) in [("op.raw", Role::Op), ("tran.raw", Role::Tran)] {
        let text = std::fs::read_to_string(directory.join(file)).expect("the raw file");
        let plots = raw_plots(&text);
        assert_eq!(plots.len(), 1, "{file}");
        assert_eq!(Role::of_analysis(&plots[0].0), Some(role), "{file}");
        for name in &plots[0].1 {
            let resolved = parsed
                .vector(&cells, role, name)
                .unwrap_or_else(|e| panic!("{file}: {e}"));
            found.insert(resolved.identity);
            count += 1;
        }
    }
    // The MOSFET of a cell and the MOSFET card each have a channel current
    // and the other currents that the option saves; the other devices'
    // currents are saved too, each by its card, a diode's `id` among them,
    // which is no channel current, and a cell's of several devices by each
    // piece.
    for path in [&["DUT", "M1"][..], &["DUT", "M2"][..]] {
        assert!(
            found.contains(&identity("channel_current", path)),
            "{found:?}"
        );
        let saved = found
            .iter()
            .filter(|id| id.path == names(path) && id.quantity.starts_with("saved_"))
            .count();
        assert!(saved >= 10, "{path:?}: {saved} saved currents of {found:?}");
    }
    for (quantity, path) in [
        ("saved_i", &["CL"][..]),
        // `Cload` and `Rload` too, as `Ckeep` and `Rkeep` are.
        ("saved_i", &["DUT", "Cload"][..]),
        ("saved_i", &["DUT", "Rload"][..]),
        ("saved_i", &["DUT", "R1", "r2"][..]),
        ("saved_id", &["DUT", "clamp"][..]),
        // `LL1` and `RL1` are told apart by their letters alone.
        ("saved_i", &["LL1"][..]),
        ("saved_i", &["RL1"][..]),
        // Switches (`B`) and VCCS (`G`) save `@...[i]` currents too.
        ("saved_i", &["S1"][..]),
        ("saved_i", &["DUT", "SW"][..]),
        ("saved_i", &["GM"][..]),
    ] {
        assert!(
            found.contains(&identity(quantity, path)),
            "{quantity} {path:?}: {found:?}"
        );
    }
    // Switch (`B`), its control's source (`G...#control`), VCVS (`E`), and
    // VCCS (`G`) resolve as class `other`, with `#control` kept whole by the
    // card rule.
    for (ngspice_dev, expected_card) in [
        ("bs1", &["S1"][..]),
        ("gs1#control", &["GS1#control"][..]),
        ("b.xdut.bsw", &["DUT", "SW"][..]),
        ("g.xdut.gsw#control", &["DUT", "GSW#control"][..]),
        ("eamp", &["AMP"][..]),
        ("ggm", &["GM"][..]),
    ] {
        assert_eq!(
            parsed.device(&cells, ngspice_dev).expect(ngspice_dev),
            Card {
                card: names(expected_card),
                piece: String::new(),
                device_class: "other",
            }
        );
    }
    // Run a bare-`save` ground-only switch deck through pinned ngspice, its
    // plot written plainly as deck.rs's `plotted` writes a switch's deck's, to
    // verify ngspice emits `v(s1#control)` alone under a bare `save`, with no
    // `v(all)` beside it, and that `Deck::vector` resolves it.
    let bare_save_deck = format!(
        "* ledare testbench bare_save_switch\n\
         RS1#control S1#control 0 1.0 noisy=0\nGS1#control 0 S1#control 0 0 1.0\n\
         BS1 0 0 I = v(0,0) * exp(-27.631021116 + (27.631021116 - 6.907755279) * min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1) * min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1) * (3 - 2 * min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1)))\n\
         .control\nset filetype=ascii\nsave \nop\nset plainwrite\nwrite {dir}/bare_op.raw all\n\
         unset plainwrite\n.endc\n.end\n",
        dir = directory.display(),
    );
    std::fs::write(directory.join("bare_save.cir"), &bare_save_deck).expect("bare_save deck");
    let ran_bare = Command::new(&ngspice)
        .arg("-b")
        .arg("bare_save.cir")
        .current_dir(&directory)
        .env("RUNFILES_DIR", &runfiles)
        .env("HOME", &directory)
        .output()
        .expect("ngspice runs bare_save");
    assert!(
        ran_bare.status.success(),
        "{}{}",
        String::from_utf8_lossy(&ran_bare.stdout),
        String::from_utf8_lossy(&ran_bare.stderr)
    );
    let bare_parsed = Deck::parse(&bare_save_deck).expect("bare_save parsed");
    let bare_plots = raw_plots(&std::fs::read_to_string(directory.join("bare_op.raw")).unwrap());
    assert_eq!(bare_plots.len(), 1);
    let mut bare_raw_names = bare_plots[0].1.clone();
    bare_raw_names.sort();
    assert_eq!(bare_raw_names, vec!["v(s1#control)"]);
    let bare_resolved: BTreeSet<Identity> = bare_plots[0]
        .1
        .iter()
        .map(|name| {
            bare_parsed
                .vector(&cells, Role::Op, name)
                .unwrap_or_else(|e| panic!("bare_op.raw {name}: {e}"))
                .identity
        })
        .collect();
    assert_eq!(
        bare_resolved,
        BTreeSet::from([identity("voltage", &["S1#control"])])
    );
    assert!(
        found.contains(&identity("voltage", &["DUT", "mid"])),
        "{found:?}"
    );
    assert!(
        found.contains(&identity("voltage", &["DUT", "sw_mid"])),
        "{found:?}"
    );
    assert!(found.contains(&identity("current", &["VDD"])), "{found:?}");
    assert!(found.contains(&identity("time", &[])), "{found:?}");
    assert!(count > found.len() / 2, "{count} vectors");
}

#[test]
fn the_pinned_ngspice_onoise_total_top_net_flips_before_and_after_noise() {
    let runfiles = runfiles::find_runfiles_dir().expect("the runfiles");
    let runfiles = std::env::current_dir().expect("a directory").join(runfiles);
    let ngspice = runfiles.join(env!("NGSPICE_RLOCATION"));
    let temporary = TestDir::new("resolve-ngspice-onoise");
    let directory = temporary.path().to_path_buf();
    let deck = format!(
        "* ledare testbench synthetic_onoise\n\
         VVIN in 0 DC 1 AC 1\n\
         R1 in onoise_total 1k\n\
         R2 onoise_total 0 1k\n\
         .control\n\
         set filetype=ascii\n\
         save v(in) v(onoise_total) i(VVIN) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
         op\n\
         write {dir}/0_0.raw all\n\
         noise v(onoise_total) VVIN dec 2 1k 10k 1\n\
         write {dir}/0_1_noise.raw all\n\
         op\n\
         write {dir}/0_op.raw all\n\
         .endc\n\
         .end\n",
        dir = directory.display(),
    );
    std::fs::write(directory.join("deck.cir"), &deck).expect("the deck");
    let ran = Command::new(&ngspice)
        .arg("-b")
        .arg("deck.cir")
        .current_dir(&directory)
        .env("RUNFILES_DIR", &runfiles)
        .env("HOME", &directory)
        .output()
        .expect("ngspice runs");
    assert!(
        ran.status.success(),
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let parsed = Deck::parse(&deck).expect("the deck");
    let empty_cells = Cells::default();

    let before = raw_plots(&std::fs::read_to_string(directory.join("0_0.raw")).unwrap());
    assert_eq!(before.len(), 1);
    assert!(
        before[0].1.iter().any(|v| v == "onoise_total"),
        "{before:?}"
    );
    assert!(
        !before[0].1.iter().any(|v| v == "v(onoise_total)"),
        "{before:?}"
    );
    for name in &before[0].1 {
        let r = parsed.vector(&empty_cells, Role::Op, name).unwrap();
        if name == "onoise_total" {
            assert_eq!(r.identity, identity("voltage", &["onoise_total"]));
        }
    }
    assert!(
        parsed
            .vector(&empty_cells, Role::Op, "v(onoise_total)")
            .is_err(),
        "wrapped spelling must be refused before noise2"
    );

    let totals = raw_plots(&std::fs::read_to_string(directory.join("0_1_noise.raw")).unwrap());
    assert_eq!(totals.len(), 1);
    assert!(
        totals[0].1.iter().any(|v| v == "v(onoise_total)"),
        "{totals:?}"
    );
    for name in &totals[0].1 {
        let r = parsed
            .vector(&empty_cells, Role::NoiseTotals, name)
            .unwrap();
        if name == "v(onoise_total)" {
            assert_eq!(r.identity, identity("output_noise_total", &[]));
        }
    }
    assert!(
        parsed
            .vector(&empty_cells, Role::NoiseTotals, "onoise_total")
            .is_err(),
        "bare spelling must be refused in noise_totals"
    );

    let after = raw_plots(&std::fs::read_to_string(directory.join("0_op.raw")).unwrap());
    assert_eq!(after.len(), 1);
    assert!(
        after[0].1.iter().any(|v| v == "v(onoise_total)"),
        "{after:?}"
    );
    assert!(!after[0].1.iter().any(|v| v == "onoise_total"), "{after:?}");
    for name in &after[0].1 {
        let r = parsed.vector(&empty_cells, Role::Capture, name).unwrap();
        if name == "v(onoise_total)" {
            assert_eq!(r.identity, identity("voltage", &["onoise_total"]));
        }
    }
    assert!(
        parsed
            .vector(&empty_cells, Role::Capture, "onoise_total")
            .is_err(),
        "bare spelling must be refused after noise2"
    );

    // Also confirm with pinned ngspice that a single-point `lin 1 1k 1k 1`
    // noise command opens `noise1` (writing `onoise_spectrum`) yet leaves a
    // subsequent `op`'s top-level `onoise_total` bare — and that `Deck::vector`
    // refuses both bare and wrapped spellings for this non-`deck.rs` noise form
    // rather than guessing.
    let lin_noise_deck = format!(
        "* ledare testbench synthetic_onoise_lin\n\
         VVIN in 0 DC 1 AC 1\n\
         R1 in onoise_total 1k\n\
         R2 onoise_total 0 1k\n\
         .control\n\
         set filetype=ascii\n\
         save v(in) v(onoise_total) i(VVIN) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
         noise v(onoise_total) VVIN lin 1 1k 1k 1\n\
         write {dir}/lin_noise.raw all\n\
         op\n\
         write {dir}/after_lin.raw all\n\
         .endc\n\
         .end\n",
        dir = directory.display(),
    );
    std::fs::write(directory.join("lin_noise.cir"), &lin_noise_deck).expect("lin_noise deck");
    let ran2 = Command::new(&ngspice)
        .arg("-b")
        .arg("lin_noise.cir")
        .current_dir(&directory)
        .env("RUNFILES_DIR", &runfiles)
        .env("HOME", &directory)
        .output()
        .expect("ngspice runs lin_noise");
    assert!(
        ran2.status.success(),
        "{}{}",
        String::from_utf8_lossy(&ran2.stdout),
        String::from_utf8_lossy(&ran2.stderr)
    );
    let lin_noise = raw_plots(&std::fs::read_to_string(directory.join("lin_noise.raw")).unwrap());
    assert_eq!(lin_noise.len(), 1);
    assert!(
        lin_noise[0].1.iter().any(|v| v == "onoise_spectrum"),
        "expected noise1 to open on lin 1 1k 1k 1: {lin_noise:?}"
    );
    let after2 = raw_plots(&std::fs::read_to_string(directory.join("after_lin.raw")).unwrap());
    assert_eq!(after2.len(), 1);
    assert!(
        after2[0].1.iter().any(|v| v == "onoise_total"),
        "expected bare onoise_total after lin 1 1k 1k 1 despite noise1 opening: {after2:?}"
    );
    assert!(
        !after2[0].1.iter().any(|v| v == "v(onoise_total)"),
        "{after2:?}"
    );
    let parsed2 = Deck::parse(&lin_noise_deck).expect("lin_noise parsed");
    assert_eq!(
        parsed2
            .vector(&empty_cells, Role::Op, "v(in)")
            .expect("v(in)")
            .identity,
        identity("voltage", &["in"])
    );
    assert!(
        parsed2
            .vector(&empty_cells, Role::Op, "onoise_total")
            .is_err(),
        "bare onoise_total must be refused when noise is outside deck.rs's form"
    );
    assert!(
        parsed2
            .vector(&empty_cells, Role::Op, "v(onoise_total)")
            .is_err(),
        "wrapped v(onoise_total) must be refused when noise is outside deck.rs's form"
    );
}
