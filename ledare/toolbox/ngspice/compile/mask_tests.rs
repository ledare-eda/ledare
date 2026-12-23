// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `mask.rs`: a mismatch mask's paths' syntax and order, which
//! devices it selects, a condition that may carry one, each path's existence
//! in a fixture before and after layout, and an extracted block's pools taken
//! whole (proposals/done/mismatch_budget.md, "Compiler boundary contract").

use buffa::MessageField;
use compile_rust_proto::ledare::sim as compile;

use crate::adapt::{condition_of, extract_fixture};
use crate::adapt_tests::{amplifier_bench, extracted_bench, qty};
use crate::mask::{MismatchMask, check};

fn listed(paths: &[&str]) -> compile::PathList {
    compile::PathList {
        paths: paths.iter().map(|path| (*path).to_string()).collect(),
        ..Default::default()
    }
}

pub(crate) fn only(paths: &[&str]) -> compile::MismatchMask {
    compile::MismatchMask {
        kind: Some(compile::mismatch_mask::Kind::Only(Box::new(listed(paths)))),
        ..Default::default()
    }
}

pub(crate) fn without(paths: &[&str]) -> compile::MismatchMask {
    compile::MismatchMask {
        kind: Some(compile::mismatch_mask::Kind::Without(Box::new(listed(
            paths,
        )))),
        ..Default::default()
    }
}

pub(crate) fn none() -> compile::MismatchMask {
    compile::MismatchMask {
        kind: Some(compile::mismatch_mask::Kind::None(true)),
        ..Default::default()
    }
}

fn read(mask: &compile::MismatchMask) -> Result<MismatchMask, String> {
    MismatchMask::from_proto(mask)
}

#[test]
fn a_masks_paths_are_references_of_devices_and_instances_sorted_and_apart() {
    let read_only = read(&only(&["DUT/MFN", "DUT/MFP", "DUT/XC/M1", "VDD"])).unwrap();
    assert_eq!(
        (read_only.word(), read_only.paths()),
        (
            "only",
            &["DUT/MFN", "DUT/MFP", "DUT/XC/M1", "VDD"].map(String::from)[..]
        )
    );
    assert!(read_only.is_only());
    assert_eq!(
        Ok(read_only),
        MismatchMask::only(["DUT/MFN", "DUT/MFP", "DUT/XC/M1", "VDD"])
    );
    assert_eq!(
        read(&without(&["DUT/XC"])),
        MismatchMask::without(["DUT/XC"])
    );
    assert_eq!(read(&none()), Ok(MismatchMask::none()));
    assert_eq!(MismatchMask::none().word(), "none");
    assert!(MismatchMask::none().paths().is_empty());

    // The kind's own refusals.
    assert_eq!(
        read(&compile::MismatchMask::default()),
        Err("a mismatch mask states none of only, without and none".to_string())
    );
    assert_eq!(
        read(&compile::MismatchMask {
            kind: Some(compile::mismatch_mask::Kind::None(false)),
            ..Default::default()
        }),
        Err("a mismatch mask's none is true where it is set".to_string())
    );
    assert_eq!(
        read(&only(&[])),
        Err(
            "a mismatch mask's only lists no path: a sample in which no device draws is none"
                .to_string()
        )
    );
    assert_eq!(
        read(&without(&[])),
        Err(
            "a mismatch mask's without lists no path: a sample in which every device draws has \
             no mask"
                .to_string()
        )
    );

    // A connection's form and a group's, in the references' words.
    let pin = read(&only(&["DUT/M1.d"])).unwrap_err();
    assert!(
        pin.starts_with(
            "'DUT/M1.d' has a connection's form, M1.d, which names a terminal or a port, not a device or an \
             instance: a mismatch mask's path is the instances that hold what it names"
        ),
        "{pin}"
    );
    let group = read(&without(&["DUT/M1+M2"])).unwrap_err();
    assert!(
        group.starts_with(
            "'DUT/M1+M2' is a group's form, M1+M2, whose members a mismatch mask lists as \
             paths of their own"
        ),
        "{group}"
    );
    // A text of no form, as the references refuse it.
    for (path, why) in [
        ("DUT//M1", "'' is no instance's name"),
        ("DUT/", "it names nothing after its last /"),
        ("D-UT/M1", "'D-UT' is no instance's name"),
        ("DUT/M1.d.e", "after the dot is no connection's name"),
    ] {
        let refused = read(&only(&[path])).unwrap_err();
        assert!(
            refused.starts_with(&format!("a mismatch mask's path '{path}' is of no form: ")),
            "{refused}"
        );
        assert!(refused.contains(why), "{refused}");
        assert!(refused.ends_with(circuit_references::FORMS), "{refused}");
    }
    // A net's name of brackets names no device or instance.
    assert!(
        read(&only(&["DUT/d[3]"]))
            .unwrap_err()
            .starts_with("'DUT/d[3]' ends in a net's name, d[3], which is no device's or")
    );

    // Order, twice, and a path under another.
    assert_eq!(
        read(&only(&["DUT/MFP", "DUT/MFN"])),
        Err(
            "a mismatch mask's only lists 'DUT/MFN' after 'DUT/MFP': its paths are sorted"
                .to_string()
        )
    );
    assert_eq!(
        read(&without(&["DUT/MFN", "DUT/MFN"])),
        Err("a mismatch mask's without lists 'DUT/MFN' twice".to_string())
    );
    assert_eq!(
        read(&only(&["DUT/XC", "DUT/XC/MFP"])),
        Err(
            "a mismatch mask's only lists 'DUT/XC' and 'DUT/XC/MFP', which is under it".to_string()
        )
    );
    assert_eq!(
        read(&only(&["DUT", "DUT/XC0", "DUT/XC/MFP"])),
        Err(
            "a mismatch mask's only lists 'DUT/XC/MFP' after 'DUT/XC0': its paths are sorted"
                .to_string()
        )
    );
    assert_eq!(
        read(&only(&["DUT", "DUT/XC/MFP", "DUT/XC0"])),
        Err("a mismatch mask's only lists 'DUT' and 'DUT/XC/MFP', which is under it".to_string())
    );
}

#[test]
fn a_mask_selects_the_devices_at_or_under_its_paths() {
    let only = read(&only(&["DUT/MFP", "DUT/X1"])).unwrap();
    let without = read(&without(&["DUT/MFP", "DUT/X1"])).unwrap();
    for (device, inside) in [
        ("DUT/X1", true),
        ("DUT/X1/M3", true),
        ("DUT/X1/X2/M3", true),
        ("DUT/MFP", true),
        ("DUT/X10/M3", false),
        ("DUT/X1M", false),
        ("DUT/MFPX", false),
        ("DUT/MFN", false),
        ("XDRIVER/X1/M3", false),
        ("DUT", false),
    ] {
        assert_eq!(only.selects(device), inside, "{device}");
        assert_eq!(without.selects(device), !inside, "{device}");
        assert!(!MismatchMask::none().selects(device), "{device}");
    }
}

#[test]
fn a_condition_carries_a_mask_of_a_monte_carlo_sample_of_mismatch_alone() {
    let condition = |sample: u32, mismatch: bool, mask: compile::MismatchMask| {
        condition_of(&compile::Condition {
            corner: "tt".to_string(),
            passive_corner: "tt".to_string(),
            temperature: MessageField::some(qty(27.0, "degC")),
            supply_scale: MessageField::some(qty(1.0, "1")),
            supply_class: "core".to_string(),
            sample,
            mismatch,
            mismatch_mask: MessageField::some(mask),
            ..Default::default()
        })
    };
    assert_eq!(
        condition(3, true, only(&["DUT/M1"])).unwrap().mismatch_mask,
        Some(MismatchMask::only(["DUT/M1"]).unwrap())
    );
    let refused = "a mismatch mask is a Monte Carlo sample's, of mismatch, and the condition is \
                   no such sample"
        .to_string();
    assert_eq!(condition(0, true, none()).unwrap_err(), refused);
    assert_eq!(condition(3, false, none()).unwrap_err(), refused);
    // Its own refusals after the condition's.
    assert_eq!(
        condition(3, true, only(&["DUT/M1.d"])).unwrap_err(),
        read(&only(&["DUT/M1.d"])).unwrap_err()
    );
    // A condition of no mask has none.
    let plain = condition_of(&compile::Condition {
        temperature: MessageField::some(qty(27.0, "degC")),
        supply_scale: MessageField::some(qty(1.0, "1")),
        sample: 3,
        mismatch: true,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(plain.mismatch_mask, None);
}

/// The amplifier's bench: DUT's M1, its children X1 and X2 of M3, and the
/// testbench's sources.
#[test]
fn a_masks_paths_name_instances_and_devices_of_the_schematic_testbench() {
    let fixture = extract_fixture(&amplifier_bench()).unwrap();
    for paths in [
        &["DUT"][..],
        &["DUT/M1"],
        &["DUT/X1"],
        &["DUT/X1/M3", "DUT/X2/M3"],
        &["IB", "VDD", "VIN"],
    ] {
        check(&read(&only(paths)).unwrap(), &fixture).unwrap();
        check(&read(&without(paths)).unwrap(), &fixture).unwrap();
    }
    check(&MismatchMask::none(), &fixture).unwrap();
    assert_eq!(
        check(&read(&only(&["DUT/M2"])).unwrap(), &fixture),
        Err(
            "a mismatch mask's path 'DUT/M2' names no instance or device of the testbench: \
             DUT has none named M2"
                .to_string()
        )
    );
    assert_eq!(
        check(&read(&without(&["DUT/X3/M3"])).unwrap(), &fixture),
        Err(
            "a mismatch mask's path 'DUT/X3/M3' names no instance or device of the testbench: \
             DUT has none named X3"
                .to_string()
        )
    );
    assert_eq!(
        check(&read(&only(&["XDUT"])).unwrap(), &fixture),
        Err(
            "a mismatch mask's path 'XDUT' names no instance or device of the testbench: the \
             testbench has none named XDUT"
                .to_string()
        )
    );
    // A device holds nothing.
    assert_eq!(
        check(&read(&only(&["DUT/M1/X"])).unwrap(), &fixture),
        Err(
            "a mismatch mask's path 'DUT/M1/X' names no instance or device of the testbench: \
             DUT/M1 is a device, which holds none"
                .to_string()
        )
    );
}

/// The amplifier extracted: its paths are its source schematic's, a device
/// of no unit among them; without the schematic, its units' alone.
#[test]
fn a_masks_paths_after_layout_are_the_source_schematics_or_the_units() {
    let mut bench = extracted_bench(true);
    bench.annotated[0].units = MessageField::some(compile::Units {
        units: vec![compile::Unit {
            instance: "X3".to_string(),
            device: "X1/M3".to_string(),
            index: 0,
            cell: "nfet".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let fixture = extract_fixture(&bench).unwrap();
    // M1 and X2/M3 have no unit, and are the schematic's.
    for paths in [
        &["DUT/M1", "DUT/X1/M3"][..],
        &["DUT/X2"],
        &["DUT/X2/M3"],
        &["DUT/X1"],
    ] {
        check(&read(&only(paths)).unwrap(), &fixture).unwrap();
    }
    assert_eq!(
        check(&read(&only(&["DUT/X1/M4"])).unwrap(), &fixture),
        Err(
            "a mismatch mask's path 'DUT/X1/M4' names no instance or device of the testbench: \
             DUT/X1 has none named M4"
                .to_string()
        )
    );
    // A card's name is no device's.
    assert!(check(&read(&only(&["DUT/X3"])).unwrap(), &fixture).is_err());

    // Without its source schematic, a module of cards names its units'
    // devices and the instances that hold them.
    bench.annotated[0].schematic = MessageField::none();
    let fixture = extract_fixture(&bench).unwrap();
    check(&read(&only(&["DUT/X1"])).unwrap(), &fixture).unwrap();
    check(&read(&only(&["DUT/X1/M3"])).unwrap(), &fixture).unwrap();
    check(&read(&only(&["DUT"])).unwrap(), &fixture).unwrap();
    assert_eq!(
        check(&read(&only(&["DUT/M1"])).unwrap(), &fixture),
        Err(
            "a mismatch mask's path 'DUT/M1' names no device of DUT's units, of which a block \
             extracted from its layout without its source schematic gives its devices"
                .to_string()
        )
    );
}

/// An extracted block's pools of several devices are taken whole at each
/// placement; a pool of one, and one of a block without pools, aren't
/// held.
#[test]
fn a_mask_takes_an_extracted_blocks_pools_whole() {
    let mut bench = extracted_bench(true);
    let pool = |devices: &[&str], key: &str| compile::Pool {
        devices: devices.iter().map(|d| (*d).to_string()).collect(),
        cards: vec!["X9".to_string()],
        key: key.to_string(),
        ..Default::default()
    };
    bench.annotated[0].pools = vec![
        pool(&["M1"], "pool of one"),
        pool(&["X1/M3", "X2/M3"], "nfet on out a vss, 1 by 1 um"),
    ];
    let fixture = extract_fixture(&bench).unwrap();
    for paths in [
        &["DUT"][..],
        &["DUT/M1"],
        &["DUT/X1", "DUT/X2"],
        &["DUT/X1/M3", "DUT/X2/M3"],
        &["VIN"],
    ] {
        check(&read(&only(paths)).unwrap(), &fixture).unwrap();
        check(&read(&without(paths)).unwrap(), &fixture).unwrap();
    }
    let split = "a mismatch mask's only splits DUT's pool of X1/M3, X2/M3 (nfet on out a vss, \
                 1 by 1 um): it selects DUT/X1/M3 and not DUT/X2/M3, whose cards dealing gives \
                 its devices in path order, not by their places; a mask takes a pool's devices \
                 whole";
    assert_eq!(
        check(&read(&only(&["DUT/X1"])).unwrap(), &fixture),
        Err(split.to_string())
    );
    assert_eq!(
        check(&read(&only(&["DUT/X1/M3"])).unwrap(), &fixture),
        Err(split.to_string())
    );
    assert_eq!(
        check(&read(&without(&["DUT/X2/M3"])).unwrap(), &fixture),
        Err(split.replace("only", "without"))
    );
    // `none` splits nothing.
    check(&MismatchMask::none(), &fixture).unwrap();

    // A block without pools has none to split.
    bench.annotated[0].pools = Vec::new();
    let fixture = extract_fixture(&bench).unwrap();
    check(&read(&only(&["DUT/X1"])).unwrap(), &fixture).unwrap();
}

/// A mask made in Rust is held to the syntax and order that one read is:
/// no mask of another syntax can be made, and a condition made in Rust
/// carries one only as a Monte Carlo sample of mismatch.
#[test]
fn a_mask_made_in_rust_is_held_to_the_read_ones_contract() {
    let empty: [&str; 0] = [];
    assert_eq!(MismatchMask::without(empty), read(&without(&[])));
    assert_eq!(MismatchMask::only(empty), read(&only(&[])));
    for paths in [
        &["DUT/M1.d"][..],
        &["DUT/M1+M2"],
        &["DUT/MFP", "DUT/MFN"],
        &["DUT/X1", "DUT/X1/M3"],
        &["DUT/M1", "DUT/M1"],
    ] {
        assert_eq!(
            MismatchMask::only(paths.iter().copied()),
            read(&only(paths))
        );
        assert_eq!(
            MismatchMask::without(paths.iter().copied()),
            read(&without(paths))
        );
        assert!(
            MismatchMask::only(paths.iter().copied()).is_err(),
            "{paths:?}"
        );
    }

    let pdk = crate::adapt_tests::load_pdk("SKY130A_PDK");
    let condition = |sample: u32, mismatch: bool| crate::adapt::Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample,
        mismatch,
        process: false,
        values: Vec::new(),
        gradient: None,
        estimated: Vec::new(),
        session_seeds: Vec::new(),
        mismatch_mask: Some(MismatchMask::none()),
        wiring_ablation: None,
    };
    for (sample, mismatch) in [(0, true), (0, false), (3, false)] {
        assert_eq!(
            condition(sample, mismatch).simulator_config(&pdk),
            Err(crate::mask::NO_SAMPLE.to_string()),
            "sample {sample}, mismatch {mismatch}"
        );
    }
    assert_eq!(
        condition(3, true)
            .simulator_config(&pdk)
            .expect("a sample of mismatch")
            .mismatch_mask,
        Some(MismatchMask::none())
    );
}
