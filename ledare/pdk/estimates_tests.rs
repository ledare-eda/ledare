// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `estimates`, of which estimates.py's `taken`, `own_figure`,
//! `dealt` and `parsed`, operating_point.py's `resting` and
//! stress_estimates.py's `cells` were the Python: each case names the
//! function whose behaviour it holds, whole results and every refusal's
//! words; estimates_extension_test.py holds the same through estimates.py
//! and stress_estimates.py.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, Message, MessageField};
use estimate_part_rust_proto::ledare::estimate_part::Fills;
use estimate_part_rust_proto::ledare::{
    ClassStress, DiffusionStress, EstimatePart, Firmness, MismatchEstimate,
};
use pdk_rust_proto::ledare::{CapacitorClass, DeviceClass, MosfetCell, Pdk};
use quantity_rust_proto::ledare::Quantity;
use simulation_rust_proto::ledare::mismatch_cell::Form;
use simulation_rust_proto::ledare::{MismatchCell, Simulation};

use super::*;

fn quantity(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn mismatch(name: &str, cell: &str, coefficient: Quantity) -> EstimatePart {
    EstimatePart {
        name: name.to_string(),
        phrase: format!("{cell} mismatch"),
        firmness: EnumValue::Known(Firmness::MEASURED),
        fills: Some(Fills::Mismatch(Box::new(MismatchEstimate {
            cell: cell.to_string(),
            parameter: format!("{cell}_p"),
            area: vec!["w".to_string(), "l".to_string()],
            parallel: "par".to_string(),
            coefficient: MessageField::some(coefficient),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn stress(name: &str) -> EstimatePart {
    EstimatePart {
        name: name.to_string(),
        phrase: "diffusion's stress".to_string(),
        firmness: EnumValue::Known(Firmness::ROUGH),
        fills: Some(Fills::Stress(Box::default())),
        ..Default::default()
    }
}

fn names(of: &[&str]) -> BTreeSet<String> {
    of.iter().map(|name| (*name).to_string()).collect()
}

fn figures(of: &[(&str, f64)]) -> BTreeMap<String, f64> {
    of.iter()
        .map(|(name, value)| ((*name).to_string(), *value))
        .collect()
}

fn estimate_error(words: &str) -> Error {
    Error::Estimate(words.to_string())
}

fn loaded() -> Vec<EstimatePart> {
    vec![
        mismatch(
            "estimated_resistor_mismatch",
            "ppolyf_u_1k",
            quantity(3.47, "%*um"),
        ),
        stress("estimated_diffusion_stress"),
        mismatch("estimated_mim_mismatch", "cap_mim", quantity(1.0, "%*um")),
    ]
}

/// estimates.py's `taken`: what a block takes of the estimates that the run
/// loaded, each once, one way.
#[test]
fn taken_accepts_a_decline_and_own_figures_of_what_the_run_loaded() {
    assert_eq!(
        taken(
            &loaded(),
            &names(&["estimated_mim_mismatch"]),
            &figures(&[
                ("estimated_resistor_mismatch", 2.5),
                ("estimated_diffusion_stress", f64::INFINITY),
            ]),
        ),
        Ok(())
    );
    assert_eq!(taken(&[], &names(&[]), &figures(&[])), Ok(()));
}

/// estimates.py's `taken`: the names that the run didn't load, declined
/// and overridden together, each once, in their order, and the names that
/// it loaded, or none.
#[test]
fn taken_refuses_what_the_run_didnt_load() {
    assert_eq!(
        taken(
            &loaded(),
            &names(&["zeta", "alpha"]),
            &figures(&[("beta", 1.0), ("alpha", 2.0)]),
        ),
        Err(estimate_error(
            "alpha, beta, zeta is no estimate that the run loaded; it loaded \
             estimated_diffusion_stress, estimated_mim_mismatch, \
             estimated_resistor_mismatch"
        ))
    );
    assert_eq!(
        taken(
            &[],
            &names(&[]),
            &figures(&[("estimated_resistor_mismatch", 1.0)])
        ),
        Err(estimate_error(
            "estimated_resistor_mismatch is no estimate that the run loaded; it loaded none"
        ))
    );
    // Words that are empty are "none", as Python's `or` made them of an
    // estimate named "".
    assert_eq!(
        taken(&[stress("")], &names(&["a"]), &figures(&[])),
        Err(estimate_error(
            "a is no estimate that the run loaded; it loaded none"
        ))
    );
}

/// estimates.py's `taken`: an estimate both declined and overridden, each
/// in their order.
#[test]
fn taken_refuses_an_estimate_both_declined_and_overridden() {
    assert_eq!(
        taken(
            &loaded(),
            &names(&["estimated_resistor_mismatch", "estimated_mim_mismatch"]),
            &figures(&[
                ("estimated_resistor_mismatch", 1.0),
                ("estimated_mim_mismatch", 1.0),
            ]),
        ),
        Err(estimate_error(
            "estimated_mim_mismatch, estimated_resistor_mismatch is both declined and overridden"
        ))
    );
}

/// estimates.py's `taken`: an own figure not above 0, as Python's `repr`
/// of a float writes it, the first by name of several.
#[test]
fn taken_refuses_an_own_figure_not_above_0() {
    for (value, written) in [
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (-1.5, "-1.5"),
        (-1e-20, "-1e-20"),
        (f64::NAN, "nan"),
        (f64::NEG_INFINITY, "-inf"),
    ] {
        assert_eq!(
            taken(
                &loaded(),
                &names(&[]),
                &figures(&[("estimated_resistor_mismatch", value)]),
            ),
            Err(estimate_error(&format!(
                "estimated_resistor_mismatch's own figure is {written}, not above 0"
            )))
        );
    }
    assert_eq!(
        taken(
            &loaded(),
            &names(&[]),
            &figures(&[
                ("estimated_resistor_mismatch", -2.0),
                ("estimated_mim_mismatch", 0.0),
            ]),
        ),
        Err(estimate_error(
            "estimated_mim_mismatch's own figure is 0.0, not above 0"
        ))
    );
}

/// estimates.py's `taken`: its refusals in their order, of inputs that two
/// of them would refuse.
#[test]
fn taken_refuses_unknown_names_then_both_then_figures() {
    assert_eq!(
        taken(
            &loaded(),
            &names(&["estimated_mim_mismatch", "unknown"]),
            &figures(&[("estimated_mim_mismatch", 0.0)]),
        ),
        Err(estimate_error(
            "unknown is no estimate that the run loaded; it loaded \
             estimated_diffusion_stress, estimated_mim_mismatch, \
             estimated_resistor_mismatch"
        ))
    );
    assert_eq!(
        taken(
            &loaded(),
            &names(&["estimated_mim_mismatch"]),
            &figures(&[("estimated_mim_mismatch", 0.0)]),
        ),
        Err(estimate_error(
            "estimated_mim_mismatch is both declined and overridden"
        ))
    );
}

/// `taken`'s halves, which a caller that converts each figure as it
/// reaches it runs apart: the names' checks, of no figure, and a figure's,
/// of its name and value alone.
#[test]
fn taken_checks_the_names_then_each_figure() {
    assert_eq!(
        taken_names(
            &loaded(),
            &names(&["unknown"]),
            &names(&["estimated_mim_mismatch"])
        ),
        Err(estimate_error(
            "unknown is no estimate that the run loaded; it loaded \
             estimated_diffusion_stress, estimated_mim_mismatch, \
             estimated_resistor_mismatch"
        ))
    );
    assert_eq!(
        taken_names(
            &loaded(),
            &names(&["estimated_mim_mismatch"]),
            &names(&["estimated_mim_mismatch"])
        ),
        Err(estimate_error(
            "estimated_mim_mismatch is both declined and overridden"
        ))
    );
    assert_eq!(
        taken_names(
            &loaded(),
            &names(&["estimated_mim_mismatch"]),
            &names(&["estimated_resistor_mismatch"])
        ),
        Ok(())
    );
    assert_eq!(taken_figure("a", 2.5), Ok(()));
    assert_eq!(taken_figure("a", f64::INFINITY), Ok(()));
    assert_eq!(
        taken_figure("a", 0.0),
        Err(estimate_error("a's own figure is 0.0, not above 0"))
    );
}

/// estimates.py's `own_figure`: a mismatch's coefficient in % um, a
/// stress's scale 1, and the refusals: an estimate of neither, and a
/// coefficient that doesn't convert, quantity.py's error.
#[test]
fn own_figure_of_a_mismatch_and_a_stress() {
    assert_eq!(
        own_figure(&mismatch("m", "c", quantity(3.47, "%*um"))),
        Ok(3.47)
    );
    assert_eq!(
        own_figure(&mismatch("m", "c", quantity(3470.0, "%*nm"))),
        Ok(3470.0 * 1e-9 / 1e-6)
    );
    assert_eq!(own_figure(&stress("s")), Ok(1.0));
    let signoff = EstimatePart {
        name: "estimated_vgb".to_string(),
        fills: Some(Fills::Signoff(Box::default())),
        ..Default::default()
    };
    assert_eq!(
        own_figure(&signoff),
        Err(estimate_error(
            "estimated_vgb is no mismatch or stress that a run deals"
        ))
    );
    let unfilled = EstimatePart {
        name: "estimated_nothing".to_string(),
        ..Default::default()
    };
    assert_eq!(
        own_figure(&unfilled),
        Err(estimate_error(
            "estimated_nothing is no mismatch or stress that a run deals"
        ))
    );
    let valueless = Quantity {
        unit: Some("%*um".to_string()),
        ..Default::default()
    };
    assert_eq!(
        own_figure(&mismatch("m", "c", valueless)),
        Err(Error::Quantity("a quantity without its value".to_string()))
    );
    assert_eq!(
        own_figure(&mismatch("m", "c", quantity(1.0, "V"))),
        Err(Error::Quantity(
            quantity::convert(1.0, "V", "%*um").unwrap_err().to_string()
        ))
    );
}

/// estimates.py's `dealt`: each estimate in its order, by its coefficient
/// in the netlists' unit of length, the block's own in its place, or
/// declined; a declined one's coefficient isn't read.
#[test]
fn dealt_deals_each_estimate_as_the_block_takes_it() {
    let estimated = vec![
        mismatch(
            "estimated_resistor_mismatch",
            "ppolyf_u_1k",
            quantity(3.47, "%*um"),
        ),
        mismatch("estimated_mim_mismatch", "cap_mim", quantity(1.0, "%*um")),
        mismatch("estimated_other", "other", quantity(1.0, "V")),
    ];
    let found = dealt(
        1e-6,
        &estimated,
        &names(&["estimated_other"]),
        &figures(&[("estimated_mim_mismatch", 2.5)]),
    )
    .unwrap();
    assert_eq!(
        found,
        vec![
            Dealt {
                name: "estimated_resistor_mismatch".to_string(),
                cell: "ppolyf_u_1k".to_string(),
                parameter: "ppolyf_u_1k_p".to_string(),
                parallel: "par".to_string(),
                scale: Some(3.47 / 100.0 * 1e-6 / 1e-6),
            },
            Dealt {
                name: "estimated_mim_mismatch".to_string(),
                cell: "cap_mim".to_string(),
                parameter: "cap_mim_p".to_string(),
                parallel: "par".to_string(),
                scale: Some(2.5 / 100.0 * 1e-6 / 1e-6),
            },
            Dealt {
                name: "estimated_other".to_string(),
                cell: "other".to_string(),
                parameter: "other_p".to_string(),
                parallel: "par".to_string(),
                scale: None,
            },
        ]
    );
    // In metres, as gf180mcuD's netlists are.
    let in_metres = dealt(1.0, &estimated[..1], &names(&[]), &figures(&[])).unwrap();
    assert_eq!(in_metres[0].scale, Some(3.47 / 100.0 * 1e-6 / 1.0));
    assert_eq!(dealt(0.0, &[], &names(&[]), &figures(&[])), Ok(Vec::new()));
}

/// estimates.py's `dealt`: `taken`'s refusals first, then estimate by
/// estimate one of no mismatch, or any where the netlists' unit isn't above
/// 0 (a NaN unit passes, as `unit <= 0` held), then a coefficient that
/// doesn't convert, quantity.py's error.
#[test]
fn dealt_refuses_taken_first_then_each_estimate() {
    let estimated = vec![
        mismatch(
            "estimated_resistor_mismatch",
            "ppolyf_u_1k",
            quantity(3.47, "%*um"),
        ),
        stress("estimated_diffusion_stress"),
    ];
    assert_eq!(
        dealt(0.0, &estimated, &names(&["unknown"]), &figures(&[]),),
        Err(estimate_error(
            "unknown is no estimate that the run loaded; it loaded \
             estimated_diffusion_stress, estimated_resistor_mismatch"
        ))
    );
    assert_eq!(
        dealt(1e-6, &estimated, &names(&[]), &figures(&[])),
        Err(estimate_error(
            "estimated_diffusion_stress is no mismatch that a netlist deals"
        ))
    );
    for unit in [0.0, -1e-6] {
        assert_eq!(
            dealt(unit, &estimated[..1], &names(&[]), &figures(&[])),
            Err(estimate_error(
                "estimated_resistor_mismatch is no mismatch that a netlist deals"
            ))
        );
    }
    let nan = dealt(f64::NAN, &estimated[..1], &names(&[]), &figures(&[])).unwrap();
    assert!(nan[0].scale.is_some_and(f64::is_nan));
    assert_eq!(
        dealt(
            1e-6,
            &[mismatch("estimated_other", "other", quantity(1.0, "V"))],
            &names(&[]),
            &figures(&[]),
        ),
        Err(Error::Quantity(
            quantity::convert(1.0, "V", "%*um").unwrap_err().to_string()
        ))
    );
}

/// estimates.py's `FIRMNESS` and `ESTIMATED`.
#[test]
fn firmness_in_the_words_that_results_quote() {
    let measured = EnumValue::Known(Firmness::MEASURED);
    let rough = EnumValue::Known(Firmness::ROUGH);
    let unstated = EnumValue::Known(Firmness::FIRMNESS_UNSPECIFIED);
    assert_eq!(firmness_words(measured), Some("Ledare's estimate"));
    assert_eq!(firmness_words(rough), Some("Ledare's rough estimate"));
    assert_eq!(firmness_words(unstated), None);
    assert_eq!(firmness_words(EnumValue::Unknown(9)), None);
    assert_eq!(estimated_words(measured), Some("Ledare's estimated"));
    assert_eq!(estimated_words(rough), Some("Ledare's roughly estimated"));
    assert_eq!(estimated_words(unstated), None);
}

/// The four phrases of ledare/spec/words.rs's `resting` and
/// operating_point.py's `resting`.
#[test]
fn resting_words_say_what_a_result_rests_on() {
    assert_eq!(
        resting_words(Resting::Dealt {
            estimated: "Ledare's estimated",
            phrase: "resistor mismatch"
        }),
        "with Ledare's estimated resistor mismatch"
    );
    assert_eq!(
        resting_words(Resting::Declined {
            estimated: "Ledare's roughly estimated",
            phrase: "resistor mismatch"
        }),
        "without Ledare's roughly estimated resistor mismatch"
    );
    assert_eq!(
        resting_words(Resting::Own {
            phrase: "resistor mismatch",
            firmness: "Ledare's estimate"
        }),
        "with the block's own resistor mismatch, in place of Ledare's estimate"
    );
    assert_eq!(
        resting_words(Resting::Documented {
            device_class: "mim"
        }),
        "with the `mim` mismatch that Ledare reads from the PDK's documented matching"
    );
}

fn pdk() -> Pdk {
    Pdk {
        name: "test".to_string(),
        capacitor_classes: vec![
            CapacitorClass {
                name: "mim".to_string(),
                cell: "CAP_MIM".to_string(),
                ..Default::default()
            },
            CapacitorClass {
                name: "mim_second".to_string(),
                cell: "cap_mim".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// The test PDK's simulator's configuration: a cell whose mismatch it
/// restores and two whose mismatch it adds, one of them the first
/// capacitor class's cell in another case.
fn simulation() -> Simulation {
    Simulation {
        mismatch_cells: vec![
            MismatchCell {
                cell: "ppolyf_u".to_string(),
                form: Some(Form::Restored(Box::default())),
                ..Default::default()
            },
            MismatchCell {
                cell: "Cap_Mim".to_string(),
                form: Some(Form::Added(Box::default())),
                ..Default::default()
            },
            MismatchCell {
                cell: "cap_bare".to_string(),
                form: Some(Form::Added(Box::default())),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// operating_point.py's `resting`: a unit of a cell that an estimate deals,
/// as the block takes it, the cells compared without their case, the first
/// estimate of the cell; Ledare's reading of the PDK's documented matching
/// where the PDK adds the cell's mismatch, by its first capacitor class or,
/// without one, the cell; and nothing where the models deal it, as of a
/// cell whose mismatch the PDK restores.
#[test]
fn resting_of_a_cell_as_the_block_takes_its_estimate() {
    let mut first = mismatch(
        "estimated_resistor_mismatch",
        "PPOLYF_U_1K",
        quantity(3.47, "%*um"),
    );
    first.phrase = "resistor mismatch".to_string();
    let mut second = mismatch("estimated_second", "ppolyf_u_1k", quantity(1.0, "%*um"));
    second.firmness = EnumValue::Known(Firmness::ROUGH);
    let estimated = vec![stress("estimated_diffusion_stress"), first, second];
    let resting = |cell: &str, declined: &[&str], overridden: &[&str]| {
        resting_of_cell(
            &pdk(),
            &simulation(),
            cell,
            &estimated,
            &names(declined),
            &names(overridden),
        )
    };
    assert_eq!(
        resting("ppolyf_u_1k", &[], &[]),
        Ok("with Ledare's estimated resistor mismatch".to_string())
    );
    assert_eq!(
        resting("ppolyf_u_1k", &["estimated_resistor_mismatch"], &[]),
        Ok("without Ledare's estimated resistor mismatch".to_string())
    );
    assert_eq!(
        resting("ppolyf_u_1k", &[], &["estimated_resistor_mismatch"]),
        Ok("with the block's own resistor mismatch, in place of Ledare's estimate".to_string())
    );
    // The second estimate of the cell is never reached.
    assert_eq!(
        resting("ppolyf_u_1k", &["estimated_second"], &[]),
        Ok("with Ledare's estimated resistor mismatch".to_string())
    );
    assert_eq!(
        resting("cap_mim", &[], &[]),
        Ok(
            "with the `mim` mismatch that Ledare reads from the PDK's documented matching"
                .to_string()
        )
    );
    assert_eq!(
        resting("CAP_BARE", &[], &[]),
        Ok(
            "with the `CAP_BARE` mismatch that Ledare reads from the PDK's documented matching"
                .to_string()
        )
    );
    assert_eq!(resting("ppolyf_u", &[], &[]), Ok(String::new()));
    assert_eq!(resting("nfet", &[], &[]), Ok(String::new()));
    // An estimate of no mismatch is of the empty cell.
    assert_eq!(
        resting("", &[], &[]),
        Ok("with Ledare's roughly estimated diffusion's stress".to_string())
    );
}

/// operating_point.py's `resting` raised a KeyError of an estimate that
/// states no firmness, which its words name; the crate's is a ValueError's
/// words.
#[test]
fn resting_of_a_cell_refuses_an_estimate_without_a_firmness() {
    let mut unstated = mismatch("estimated_unstated", "cell", quantity(1.0, "%*um"));
    unstated.firmness = EnumValue::Known(Firmness::FIRMNESS_UNSPECIFIED);
    assert_eq!(
        resting_of_cell(
            &pdk(),
            &simulation(),
            "cell",
            &[unstated],
            &names(&[]),
            &names(&[])
        ),
        Err(estimate_error(
            "estimated_unstated states no firmness, which its words name"
        ))
    );
}

/// Field 999, a varint, which no message of an estimate's part has.
const UNKNOWN: [u8; 3] = [0xb8, 0x3e, 0x01];

const UNCARRIED: &str = "test's estimate estimated_resistor_mismatch has fields that a \
                         EstimatePart doesn't carry: read it as a PdkEstimate, in a program \
                         that loads the sign-off file";

/// estimates.py's `parsed`: a part's bytes read as the part, whole.
#[test]
fn parsed_reads_an_estimates_part() {
    let part = mismatch(
        "estimated_resistor_mismatch",
        "ppolyf_u_1k",
        quantity(3.47, "%*um"),
    );
    assert_eq!(parsed("test", &part.encode_to_vec()), Ok(part));
}

/// estimates.py's `parsed` refused a part with a field that it doesn't
/// carry, at its top and in a message that it holds alike, as its unknown
/// fields discarded change its size; and bytes that don't decode are
/// protobuf's DecodeError.
#[test]
fn parsed_refuses_a_field_that_the_part_doesnt_carry() {
    let part = mismatch(
        "estimated_resistor_mismatch",
        "ppolyf_u_1k",
        quantity(3.47, "%*um"),
    );
    let mut top = part.encode_to_vec();
    top.extend(UNKNOWN);
    assert_eq!(
        parsed("test", &top),
        Err(Error::Estimate(UNCARRIED.to_string()))
    );
    let Some(Fills::Mismatch(form)) = &part.fills else {
        unreachable!("a mismatch's part");
    };
    let mut inner = form.encode_to_vec();
    inner.extend(UNKNOWN);
    let mut nested = part.clone();
    nested.fills = Some(Fills::Mismatch(Box::new(
        MismatchEstimate::decode_from_slice(&inner).unwrap(),
    )));
    let nested = nested.encode_to_vec();
    assert!(EstimatePart::decode_from_slice(&nested).is_ok());
    assert_eq!(
        parsed("test", &nested),
        Err(Error::Estimate(UNCARRIED.to_string()))
    );
    assert_eq!(
        parsed("test", &[0xff]),
        Err(Error::Decode(
            "Error parsing message with type 'ledare.EstimatePart'".to_string()
        ))
    );
}

fn mosfets() -> Pdk {
    let class = |name: &str, nmos: &str, pmos: &str| DeviceClass {
        name: name.to_string(),
        nmos: MessageField::some(MosfetCell {
            cell: nmos.to_string(),
            ..Default::default()
        }),
        pmos: MessageField::some(MosfetCell {
            cell: pmos.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    };
    Pdk {
        name: "test".to_string(),
        device_classes: vec![
            class("core", "nfet_03v3", "pfet_03v3"),
            class("io", "nfet_06v0", "pfet_06v0"),
        ],
        ..Default::default()
    }
}

fn shifted(device_class: &str, polarity: &str, kvth0: f64) -> ClassStress {
    ClassStress {
        device_class: device_class.to_string(),
        polarity: polarity.to_string(),
        kvth0: MessageField::some(quantity(kvth0, "V*m")),
        ku0: MessageField::some(quantity(2.0, "m")),
        wkvth0: MessageField::some(quantity(3.0, "m")),
        wku0: MessageField::some(quantity(4.0, "m")),
        reference: MessageField::some(quantity(5.0, "m")),
        ..Default::default()
    }
}

fn stresses(of: Vec<(&str, Vec<ClassStress>)>) -> BTreeMap<String, DiffusionStress> {
    of.into_iter()
        .map(|(name, classes)| {
            (
                name.to_string(),
                DiffusionStress {
                    classes,
                    ..Default::default()
                },
            )
        })
        .collect()
}

fn coefficients(kvth0: f64) -> StressCoefficients {
    StressCoefficients {
        kvth0,
        ku0: 2.0,
        wkvth0: 3.0,
        wku0: 4.0,
        reference: 5.0,
    }
}

/// stress_estimates.py's `cells`: of each class by its role, the
/// descriptor's cell of the polarity, in the order of the estimates' names
/// and of each one's classes, each coefficient in its field's unit; an
/// estimate of no classes shifts nothing.
#[test]
fn stress_cells_by_their_classes_roles() {
    let mut reference = shifted("io", "nmos", 1.5);
    reference.reference = MessageField::some(quantity(5.0e6, "um"));
    let given = stresses(vec![
        ("estimated_b", vec![shifted("core", "pmos", 2.5)]),
        ("estimated_a", vec![shifted("core", "nmos", 1.0), reference]),
        ("estimated_c", vec![]),
    ]);
    assert_eq!(
        stress_cells(&mosfets(), &given),
        Ok(vec![
            ("nfet_03v3".to_string(), Polarity::Nmos, coefficients(1.0)),
            ("nfet_06v0".to_string(), Polarity::Nmos, coefficients(1.5)),
            ("pfet_03v3".to_string(), Polarity::Pmos, coefficients(2.5)),
        ])
    );
    assert_eq!(Polarity::Nmos.name(), "nmos");
    assert_eq!(Polarity::Pmos.name(), "pmos");
    assert_eq!(stress_cells(&mosfets(), &BTreeMap::new()), Ok(vec![]));
}

/// stress_estimates.py's `cells` refused, in this order, a class that the
/// descriptor doesn't have (pdk.py's PdkError), a polarity of neither
/// MOSFET, a cell that two shift, and a coefficient of another dimension.
#[test]
fn stress_cells_refuses_in_the_pythons_order() {
    let refused = |of: Vec<(&str, Vec<ClassStress>)>| stress_cells(&mosfets(), &stresses(of));
    let pdk_error = Error::Pdk("test has no device class 'hv' (it has: core, io)".to_string());
    assert_eq!(
        refused(vec![("estimated_a", vec![shifted("hv", "nmos", 1.0)])]),
        Err(pdk_error.clone())
    );
    // Before its polarity, as the class is looked up first.
    assert_eq!(
        refused(vec![("estimated_a", vec![shifted("hv", "NMOS", 1.0)])]),
        Err(pdk_error)
    );
    assert_eq!(
        refused(vec![("estimated_a", vec![shifted("core", "NMOS", 1.0)])]),
        Err(estimate_error(
            "estimated_a: 'NMOS' is no polarity, nmos or pmos"
        ))
    );
    let mut wrong = shifted("core", "nmos", 1.0);
    wrong.ku0 = MessageField::some(quantity(2.0, "V"));
    // The cell that a later estimate shifts again, before its coefficients.
    assert_eq!(
        refused(vec![
            ("estimated_a", vec![shifted("core", "nmos", 1.0)]),
            ("estimated_b", vec![wrong.clone()]),
        ]),
        Err(estimate_error("estimated_b: nfet_03v3 is shifted twice"))
    );
    assert_eq!(
        refused(vec![("estimated_a", vec![wrong])]),
        Err(Error::Quantity(
            quantity::value_in(&quantity(2.0, "V"), "m")
                .unwrap_err()
                .to_string()
        ))
    );
    let mut unset = shifted("core", "nmos", 1.0);
    unset.reference = MessageField::none();
    assert_eq!(
        refused(vec![("estimated_a", vec![unset])]),
        Err(Error::Quantity("a quantity without its value".to_string()))
    );
}

/// stress_estimates.py's `coefficients`, `{part.name: part.stress for part
/// in loaded}`, which main's Python gave `cells`: of a stress estimate's part
/// and one of another kind of its name after it, the other's empty stress,
/// which shifts nothing; the other way round, the stress.
#[test]
fn stresses_of_parts_by_their_names_the_last_of_a_name() {
    let mut given = stress("s");
    given.fills = Some(Fills::Stress(Box::new(DiffusionStress {
        classes: vec![shifted("core", "nmos", 1.0)],
        ..Default::default()
    })));
    let other = mismatch("s", "ppolyf_u_1k", quantity(3.47, "%*um"));
    let empty: BTreeMap<String, DiffusionStress> =
        [("s".to_string(), DiffusionStress::default())].into();
    assert_eq!(super::stresses(&[given.clone(), other.clone()]), empty);
    assert_eq!(stress_cells(&mosfets(), &empty), Ok(vec![]));
    let found = super::stresses(&[other, given]);
    assert_eq!(
        stress_cells(&mosfets(), &found),
        Ok(vec![(
            "nfet_03v3".to_string(),
            Polarity::Nmos,
            coefficients(1.0)
        )])
    );
    // One of each name, in their names' order.
    let more = super::stresses(&[stress("b"), stress("a")]);
    assert_eq!(more.keys().collect::<Vec<_>>(), ["a", "b"]);
}
