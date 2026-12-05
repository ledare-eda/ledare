// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The device sizes' check on circuits that the schematic API builds
//! (device_sizes_fixtures.py): on answers and bins of the test's own, a
//! transistor within its bins and in none, bins whose union is a rectangle,
//! a testbench's ideal elements, a finger's width, an unbinned model and an
//! unchecked class, a class's sizes, a passive's sizes and a capacitor's
//! area, a placed block's devices, an answer that isn't the classes', and
//! what the check can't see; on each PDK's answer and its models' bins, what
//! the DRC review found, each PDK's MIM, resistors, diodes and transistors;
//! and the program's reports of the inverter of the sign-off tests' diagram,
//! as the Python's report tests read them. The reports' part that the check
//! writes is the golden test's (testdata/device_sizes_reports_golden.txtpb).

use std::collections::BTreeMap;

use device_sizes::{Error, findings};
use model_bins_rust_proto::ledare::{CellBins, ModelBin, ModelBins};
use pdk_rust_proto::ledare::Unchecked;
use report_rust_proto::ledare::SignoffFinding;
use signoff_fixtures::{bins, circuit, pdk, report, signoff};
use signoff_rust_proto::ledare::{
    ClassSizes, DeviceSizeLimits, DeviceSizes, SizeLimits, class_sizes, device_sizes as answer,
};

const PACKAGE: &str = "ledare/toolbox/signoff/device_sizes";
const HAZARD: &str = "device_sizes";

fn bin(w0: i64, w1: i64, l0: i64, l1: i64) -> ModelBin {
    ModelBin {
        min_width_nm: w0,
        max_width_nm: w1,
        min_length_nm: l0,
        max_length_nm: l1,
        ..Default::default()
    }
}

/// Bins of the test's own for GF180MCU's core NMOS, which leave out the
/// short and wide corner: fingers up to 2 um wide at every length, wider
/// ones of 1 um and longer; its PMOS's model unbinned.
fn test_bins() -> ModelBins {
    ModelBins {
        cells: vec![
            CellBins {
                cell: "nfet_03v3".to_string(),
                bins: vec![
                    bin(220, 2_000, 280, 10_000),
                    bin(220, 10_000, 1_000, 10_000),
                ],
                ..Default::default()
            },
            CellBins {
                cell: "pfet_03v3".to_string(),
                unbinned: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn unchecked() -> Unchecked {
    Unchecked {
        reason: "a test's".to_string(),
        ..Default::default()
    }
}

fn class(name: &str, allowed: class_sizes::Allowed, source: &str) -> ClassSizes {
    ClassSizes {
        device_class: name.to_string(),
        allowed: Some(allowed),
        source: source.to_string(),
        ..Default::default()
    }
}

fn sized(sizes: SizeLimits) -> class_sizes::Allowed {
    class_sizes::Allowed::Sizes(Box::new(sizes))
}

/// The capacitors' class of `test_answer`, the MIM from 5 to 30 um a side.
fn mim_sides() -> ClassSizes {
    class(
        "mim",
        sized(SizeLimits {
            min_width_nm: 5_000,
            min_length_nm: 5_000,
            max_width_nm: 30_000,
            max_length_nm: 30_000,
            ..Default::default()
        }),
        "a generator",
    )
}

/// An answer of the test's own for GF180MCU's classes: the core
/// transistors by their models' bins, the thick-oxide ones unchecked (or
/// by `thick`), the 1K resistor of one width and a length from 2 um, and
/// `capacitors`.
fn answer_of(thick: Option<SizeLimits>, capacitors: Vec<ClassSizes>) -> DeviceSizes {
    let thick = match thick {
        Some(sizes) => class("thick_oxide", sized(sizes), ""),
        None => class(
            "thick_oxide",
            class_sizes::Allowed::Unchecked(Box::new(unchecked())),
            "",
        ),
    };
    DeviceSizes {
        answer: Some(answer::Answer::Limits(Box::new(DeviceSizeLimits {
            mosfets: vec![
                class("core", class_sizes::Allowed::ModelBins(true), "the bins"),
                thick,
            ],
            resistors: vec![
                class(
                    "poly_high",
                    sized(SizeLimits {
                        widths_nm: vec![1_000],
                        min_length_nm: 2_000,
                        ..Default::default()
                    }),
                    "a list",
                ),
                class(
                    "poly_p",
                    class_sizes::Allowed::Unchecked(Box::new(unchecked())),
                    "",
                ),
            ],
            capacitors,
            ..Default::default()
        }))),
        source: "the tests' sources".to_string(),
        ..Default::default()
    }
}

fn test_answer() -> DeviceSizes {
    answer_of(None, vec![mim_sides()])
}

fn found_by(
    fixture: &str,
    hazard: &DeviceSizes,
    bins: &ModelBins,
) -> Result<Vec<SignoffFinding>, Error> {
    findings(&circuit(PACKAGE, fixture), hazard, bins)
}

/// Each finding of `fixture`'s circuit, gf180mcuD's, its item's context.
fn found(fixture: &str, hazard: &DeviceSizes, bins: &ModelBins) -> BTreeMap<String, String> {
    found_by(&format!("{fixture}_gf180mcuD"), hazard, bins)
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
        .into_iter()
        .map(|f| (f.item, f.context))
        .collect()
}

fn items(found: &BTreeMap<String, String>) -> Vec<&str> {
    found.keys().map(String::as_str).collect()
}

fn words(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn a_transistor_within_its_bins_finds_nothing() {
    for fixture in ["nmos_220_280", "nmos_2000_10000", "nmos_10000_1000"] {
        assert_eq!(
            found(fixture, &test_answer(), &test_bins()),
            BTreeMap::new(),
            "{fixture}"
        );
    }
}

/// A finding of a rule, by the device, with its class's source, no figure
/// and no point, of the device; between the bins, as beyond them. As the bins' union is no
/// rectangle, it names the nearest bin.
#[test]
fn a_transistor_in_no_bin_falls_short() {
    let found_one =
        found_by("nmos_5000_500_gf180mcuD", &test_answer(), &test_bins()).expect("the findings");
    assert_eq!(found_one.len(), 1);
    let finding = &found_one[0];
    assert_eq!(
        (
            finding.hazard.as_str(),
            finding.item.as_str(),
            finding.value,
            finding.limit
        ),
        (HAZARD, "M1", 0.0, 0.0)
    );
    assert_eq!((finding.ratio, finding.unit.as_str()), (0.0, ""));
    assert!(finding.x_um.is_none() && finding.y_um.is_none());
    assert_eq!(finding.devices, ["M1"]);
    assert!(finding.nets.is_empty());
    assert_eq!(
        (finding.source.as_str(), finding.guideline),
        ("the bins", false)
    );
    assert_eq!(
        finding.context,
        "its fingers, 5 um wide and 0.5 um long, are in no bin of nfet_03v3's models, of \
         which the nearest holds fingers from 0.22 um to 10 um wide and from 1 um to 10 um long"
    );
    assert_eq!(
        items(&found("m2_1000_20000", &test_answer(), &test_bins())),
        ["M2"]
    );
}

/// Bins that meet, and bins that overlap, are a rectangle, which a
/// transistor beyond it is told.
#[test]
fn bins_whose_union_is_a_rectangle_are_named_whole() {
    for second in [bin(220, 2_000, 1_001, 10_000), bin(220, 2_000, 900, 10_000)] {
        let bins = ModelBins {
            cells: vec![CellBins {
                cell: "nfet_03v3".to_string(),
                bins: vec![bin(220, 2_000, 280, 1_000), second.clone()],
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(
            found("nmos_3000_500", &test_answer(), &bins),
            words(&[(
                "M1",
                "its fingers, 3 um wide and 0.5 um long, are in no bin of nfet_03v3's models, \
                 whose 2 bins hold fingers from 0.22 um to 2 um wide and from 0.28 um to 10 um long"
            )]),
            "{second:?}"
        );
    }
}

/// A testbench's ideal elements are of no class of the PDK's; a device of a
/// kind that the check doesn't know is its error.
#[test]
fn ideal_elements_have_no_class() {
    assert_eq!(
        found("bench", &test_answer(), &test_bins()),
        BTreeMap::new()
    );
    match found_by("bench_q1_gf180mcuD", &test_answer(), &test_bins()) {
        Err(Error::Sizes(words)) => assert!(
            words.contains("Q1 is a device of kind None, whose sizes the check doesn't know"),
            "{words}"
        ),
        other => panic!("{other:?}"),
    }
}

/// Four fingers, each 2 um wide, of 8 um in all, within the bin of short
/// fingers; two, each 4 um wide, in none.
#[test]
fn it_holds_each_finger_not_the_whole_width() {
    assert_eq!(
        found("nmos_8000_500_f4", &test_answer(), &test_bins()),
        BTreeMap::new()
    );
    assert_eq!(
        items(&found("nmos_8000_500_f2", &test_answer(), &test_bins())),
        ["M1"]
    );
}

#[test]
fn an_unbinned_model_and_an_unchecked_class_hold_nothing() {
    assert_eq!(
        found("unbinned", &test_answer(), &test_bins()),
        BTreeMap::new()
    );
}

/// Each finger's width, which it names so, and its length, against the
/// sizes of a class that the answer gives by its source.
#[test]
fn a_transistor_class_by_the_sizes_that_its_source_states() {
    let answer = answer_of(
        Some(SizeLimits {
            max_width_nm: 10_000,
            max_length_nm: 1_000,
            ..Default::default()
        }),
        vec![mim_sides()],
    );
    assert_eq!(
        found("thick", &answer, &test_bins()),
        words(&[(
            "M2",
            "its finger width, 20 um, is above the most that thick_oxide allows, 10 um; its \
             length, 2 um, is above the most that thick_oxide allows, 1 um"
        )])
    );
}

/// Each of its sizes that its class doesn't allow, with what the class
/// allows: a width that isn't one of its widths, a length below its least,
/// and a capacitor above its most on both sides.
#[test]
fn a_passives_sizes_against_its_classs() {
    assert_eq!(
        found("passives", &test_answer(), &test_bins()),
        words(&[
            (
                "R2",
                "its width, 2 um, isn't one that poly_high allows, 1 um; its length, 1 um, is \
                 below the least that poly_high allows, 2 um"
            ),
            (
                "C2",
                "its width, 31 um, is above the most that mim allows, 30 um; its length, 40 um, \
                 is above the most that mim allows, 30 um"
            ),
        ])
    );
}

/// Its width times its length, where its class states an area, whatever its
/// sides: at its least and its most, and beyond the most.
#[test]
fn a_capacitors_area_against_its_classs() {
    let answer = answer_of(
        None,
        vec![class(
            "mim",
            sized(SizeLimits {
                min_area_nm2: 25_000_000,
                max_area_nm2: 10_000_000_000,
                ..Default::default()
            }),
            "a generator",
        )],
    );
    assert_eq!(
        found("mim_areas", &answer, &test_bins()),
        words(&[(
            "C3",
            "its area, 10050 um^2, is above the most that mim allows, 10000 um^2"
        )])
    );
}

#[test]
fn a_placed_blocks_devices_by_their_paths() {
    let found =
        found_by("grandparent_gf180mcuD", &test_answer(), &test_bins()).expect("the findings");
    let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["M1", "XP/X1:M1"]);
    let devices: Vec<&[String]> = found.iter().map(|f| f.devices.as_slice()).collect();
    assert_eq!(devices, [["M1".to_owned()], ["XP/X1:M1".to_owned()]]);
}

#[test]
fn a_pdk_that_doesnt_answer_by_its_classes_finds_nothing() {
    let unchecked = DeviceSizes {
        answer: Some(answer::Answer::Unchecked(Box::new(unchecked()))),
        ..Default::default()
    };
    assert_eq!(
        found("nmos_5000_500", &unchecked, &test_bins()),
        BTreeMap::new()
    );
}

/// What the check can't see is its error: a module of SPICE text, a class
/// that the answer doesn't name, and a cell without bins.
#[test]
fn what_it_cant_see_is_its_error() {
    let error = |fixture: &str, hazard: &DeviceSizes, bins: &ModelBins| -> String {
        match found_by(&format!("{fixture}_gf180mcuD"), hazard, bins) {
            Err(Error::Sizes(words)) => words,
            other => panic!("{fixture}: {other:?}"),
        }
    };
    assert!(error("spice", &test_answer(), &test_bins()).contains("SPICE text"));
    let words = error("mim_9000_9000", &answer_of(None, Vec::new()), &test_bins());
    assert!(
        words.contains("C1 is of class 'mim', which the PDK's answer doesn't name"),
        "{words}"
    );
    let words = error("nmos_1000_500", &test_answer(), &ModelBins::default());
    assert!(
        words.contains("M1's cell, nfet_03v3, has no bins in the PDK's models"),
        "{words}"
    );
}

/// Each finding of `fixture`'s circuit on `name`, by the PDK's answer and
/// its models' bins, its item's context.
fn on_pdk(name: &str, fixture: &str) -> BTreeMap<String, String> {
    let answer = signoff(PACKAGE, name)
        .device_sizes
        .as_option()
        .cloned()
        .unwrap_or_default();
    found_by(&format!("{fixture}_{name}"), &answer, &bins(PACKAGE, name))
        .unwrap_or_else(|e| panic!("{fixture} on {name}: {e:?}"))
        .into_iter()
        .map(|f| (f.item, f.context))
        .collect()
}

/// sky130A's MIM: its generator's sizes, as capm.1 and capm.12 give no
/// figure: the least and the most pass, and a side a grid step beyond
/// either doesn't.
#[test]
fn a_sky130a_mim_from_2_to_30_um_a_side() {
    assert_eq!(on_pdk("sky130A", "mim_2000_2000"), BTreeMap::new());
    assert_eq!(on_pdk("sky130A", "mim_30000_30000"), BTreeMap::new());
    assert_eq!(
        on_pdk("sky130A", "mim_2000_2000_w1995"),
        words(&[(
            "C1",
            "its width, 1.995 um, is below the least that mim allows, 2 um"
        )])
    );
    assert_eq!(
        on_pdk("sky130A", "mim_30000_30000_l30005"),
        words(&[(
            "C1",
            "its length, 30.005 um, is above the most that mim allows, 30 um"
        )])
    );
    assert_eq!(
        on_pdk("sky130A", "mim_40000_40000"),
        words(&[(
            "C1",
            "its width, 40 um, is above the most that mim allows, 30 um; its length, 40 um, is \
             above the most that mim allows, 30 um"
        )])
    );
}

/// MIMTM.8a's and 8b's areas, 25 to 10000 um^2, whatever its sides: one of
/// 50 by 200 um passes, which its generator would clamp to 100 um a side, as
/// does one of 4 by 6.25 um; one a grid step longer than 100 um square, and
/// one a grid step shorter than 6.25 um, don't.
#[test]
fn a_gf180mcud_mim_by_its_area() {
    assert_eq!(on_pdk("gf180mcuD", "mim_5000_5000"), BTreeMap::new());
    assert_eq!(on_pdk("gf180mcuD", "mim_50000_200000"), BTreeMap::new());
    assert_eq!(
        on_pdk("gf180mcuD", "mim_5000_5000_w4000_l6250"),
        BTreeMap::new()
    );
    assert_eq!(
        on_pdk("gf180mcuD", "mim_100000_100005"),
        words(&[(
            "C1",
            "its area, 10000.5 um^2, is above the most that mim allows, 10000 um^2"
        )])
    );
    assert_eq!(
        on_pdk("gf180mcuD", "mim_5000_5000_w4000_l6245"),
        words(&[(
            "C1",
            "its area, 24.98 um^2, is below the least that mim allows, 25 um^2"
        )])
    );
}

/// Each class's least width, PRES.1's and HRES.2's, and its least length,
/// its generator's, 1 um, as the manual gives none: a resistor at both
/// passes, and one a grid step narrower or shorter, which the class's
/// constructor refuses too (device_sizes_test.py), doesn't.
#[test]
fn a_gf180mcud_resistor_from_its_generators_least_length() {
    let grid = pdk(PACKAGE, "gf180mcuD").grid_nm;
    for (name, width) in [("poly_p", 800), ("poly_high", 1_000)] {
        assert_eq!(
            on_pdk("gf180mcuD", &format!("{name}_1000")),
            BTreeMap::new(),
            "{name}"
        );
        assert_eq!(
            on_pdk("gf180mcuD", &format!("{name}_1000_l995")),
            words(&[(
                "R1",
                &format!("its length, 0.995 um, is below the least that {name} allows, 1 um")
            )]),
        );
        let narrower = width - grid;
        assert_eq!(
            on_pdk("gf180mcuD", &format!("{name}_1000_w{narrower}")),
            words(&[(
                "R1",
                &format!(
                    "its width, {} um, is below the least that {name} allows, {} um",
                    narrower as f64 / 1000.0,
                    width as f64 / 1000.0
                )
            )]),
        );
    }
}

/// A diode of each class at its least sides passes, and one a grid step
/// narrower, which the class's constructor refuses too
/// (device_sizes_test.py), doesn't where its source states a width: on
/// sky130A, its generator's 0.45 um; on gf180mcuD, DF.9's COMP area,
/// 0.2025 um^2, and its PCells' 0.36 um sides. Each class is a diode of one
/// block, named by its class.
#[test]
fn each_pdks_diodes_from_their_least() {
    for (name, short) in [
        (
            "sky130A",
            "its width, 0.445 um, is below the least that {} allows, 0.45 um",
        ),
        (
            "gf180mcuD",
            "its area, 0.20025 um^2, is below the least that {} allows, 0.2025 um^2",
        ),
    ] {
        let classes: Vec<String> = pdk(PACKAGE, name)
            .diode_classes
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert!(!classes.is_empty(), "{name}");
        assert_eq!(on_pdk(name, "diodes_least"), BTreeMap::new(), "{name}");
        let expected: BTreeMap<String, String> = classes
            .iter()
            .map(|c| (format!("D_{c}"), short.replace("{}", c)))
            .collect();
        assert_eq!(on_pdk(name, "diodes_narrow"), expected, "{name}");
    }
}

/// A transistor at its class's least sizes is within its bins, and one
/// longer than the longest is in none, of every class and polarity, each a
/// transistor of one block, named by its class and polarity; each PDK's
/// bins are a rectangle.
#[test]
fn each_pdks_transistors_by_their_bins() {
    for name in ["gf180mcuD", "sky130A"] {
        let descriptor = pdk(PACKAGE, name);
        let bins = bins(PACKAGE, name);
        assert_eq!(on_pdk(name, "transistors_least"), BTreeMap::new(), "{name}");
        let beyond = on_pdk(name, "transistors_beyond");
        let mut devices = 0;
        for c in &descriptor.device_classes {
            for (polarity, cell) in [("n", &c.nmos), ("p", &c.pmos)] {
                let cell = cell.as_option().map(|m| m.cell.clone()).unwrap_or_default();
                let narrowest = bins
                    .cells
                    .iter()
                    .find(|b| b.cell == cell)
                    .and_then(|b| b.bins.iter().map(|b| b.min_width_nm).min())
                    .unwrap_or_else(|| panic!("{cell}'s bins"));
                let device = format!("M_{}_{polarity}", c.name);
                let context = beyond
                    .get(&device)
                    .unwrap_or_else(|| panic!("{device} on {name}"));
                let words = format!("bins hold fingers from {} um", narrowest as f64 / 1000.0);
                assert!(context.contains(&words), "{device}: {context}");
                devices += 1;
            }
        }
        assert_eq!(beyond.len(), devices, "{name}");
    }
}

/// res_high_po_0p35's 0.35 um alone, which the class's constructor holds
/// too, so the circuit's device is changed by hand.
#[test]
fn a_sky130a_resistor_of_another_width() {
    assert_eq!(on_pdk("sky130A", "poly_high_5000"), BTreeMap::new());
    assert_eq!(
        on_pdk("sky130A", "poly_high_5000_w690"),
        words(&[(
            "R1",
            "its width, 0.69 um, isn't one that poly_high allows, 0.35 um"
        )])
    );
}

/// The device sizes' findings of a report, by their items.
fn held(fixture: &str) -> (report_rust_proto::ledare::SignoffReport, Vec<String>) {
    let found = report(PACKAGE, fixture);
    let items = found
        .findings
        .iter()
        .filter(|f| f.hazard == HAZARD)
        .map(|f| f.item.clone())
        .collect();
    (found, items)
}

/// The report of the inverter of the sign-off tests' diagram drawn on
/// gf180mcuD: the check ran and found nothing; with its NMOS made longer
/// than its models' bins, which the cell doesn't see, it finds the NMOS,
/// last in the report, by the PDK's bins and by the test's own.
#[test]
fn it_checks_the_circuits_devices() {
    let (found, items) = held("inverter_gf180mcuD");
    assert!(found.checked.iter().any(|h| h == HAZARD));
    assert!(items.is_empty(), "{items:?}");
    let (found, items) = held("inverter_long_gf180mcuD");
    assert_eq!(items, ["MN"]);
    assert_eq!(
        found.findings.last().map(|f| f.hazard.as_str()),
        Some(HAZARD)
    );
    let (found, _) = held("inverter_long_bins_gf180mcuD");
    assert_eq!(found.findings.last().map(|f| f.item.as_str()), Some("MN"));
}

/// No bins: the check's error, which keeps it from the checked.
#[test]
fn an_error_keeps_it_from_the_checked() {
    let found = report(PACKAGE, "inverter_unbinned_gf180mcuD");
    assert!(!found.checked.iter().any(|h| h == HAZARD));
    let errors: Vec<(&str, &str)> = found
        .errors
        .iter()
        .map(|e| (e.hazard.as_str(), e.reason.as_str()))
        .collect();
    assert_eq!(
        errors,
        [(
            HAZARD,
            "MN's cell, nfet_03v3, has no bins in the PDK's models"
        )]
    );
}
