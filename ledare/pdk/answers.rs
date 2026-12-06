// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the two files that Ledare fills from a PDK package's estimates, each
//! the program of an action of its own:
//!
//! 1. The layout pools' answers (`ledare/pool_answers.bzl`, mnemonic
//!    `LedarePoolAnswers`): the PDK descriptor's answers (`DescriptorSignoff`),
//!    filled first from the estimates that the pools' planning reads
//!    (`--planned`), as the block takes them (`--taken-estimates`), then from
//!    any other `--estimate`, written as a `ledare.DescriptorAnswers`.
//! 2. The sign-off tool's configuration
//!    (`ledare/toolbox/signoff/program/config.bzl`, mnemonic
//!    `LedareSignoffConfig`): the PDK's own `ledare.SignoffToolConfig`
//!    (`--signoff-tool`) with each left-out figure of its hazards filled from
//!    `--estimate` (`PdkEstimate` read parts), and the fill's records in its
//!    `fills`, in the fill's order.
//!
//! Usage:
//!
//!     answers --descriptor=<pdk.binpb> [--planned=<estimate_read.binpb> ...]
//!         [--estimate=<estimate_read.binpb> ...] [--taken-estimates=<path>]
//!         --out=<path>
//!     answers --descriptor=<pdk.binpb> --signoff-tool=<signoff_tool.binpb>
//!         [--estimate=<estimate_read.binpb> ...] --out=<path>

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::{Inline, Message, MessageField};
use estimates_rust_proto::ledare::PdkEstimate;
use estimates_rust_proto::ledare::pdk_estimate::Fills;
use ledare_literals::{float as format_py_float, quoted};
use pdk_rust_proto::ledare::Pdk;
use planned_estimates::{
    EstimateMeta, PendingFill, decode_strict, estimate_name_from_path, read_bytes, record_of,
    refuse_earlier, taken_of, where_text,
};
use quantity_rust_proto::ledare::Quantity;
use signoff_command::{Help, Option_, Stored, Style, Table, parse_table};
use signoff_rust_proto::ledare::class_sizes::Allowed;
use signoff_rust_proto::ledare::{
    ButtedTapRules, ButtedTaps, ClassSizes, ContactCoverage, ContactCoverageRules,
    DeviceSizeLimits, DeviceSizes, FanoutLimit, GuardRingRules, GuardRings, HazardAnswers,
    MosCapacitorArea, MosCapacitorAreaLimit, RedundantCutRules, RedundantCuts, ResistorClasses,
    RoutingOverResistors, SizeLimits, SourceTapDistance, SourceTapRule, SpeedCriticalFanout,
    TapContactArea, TapContacts, UShapedDiffusion, UShapedDiffusionRule, WellBias, WellBiasRules,
};
use signoff_tool_rust_proto::ledare::SignoffToolConfig;

const PROGRAM: &str = "answers";

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--descriptor", true).path(),
        Option_::stored("--signoff-tool", false).path(),
        Option_::appended("--estimate").path(),
        Option_::appended("--planned").path(),
        Option_::stored("--taken-estimates", false).path(),
        Option_::stored("--out", true).path(),
    ]
}

fn meta_of_pdk_estimate(estimate: &PdkEstimate) -> EstimateMeta<'_> {
    EstimateMeta {
        name: &estimate.name,
        phrase: &estimate.phrase,
        missing: &estimate.missing,
        source: &estimate.source,
        firmness: estimate.firmness,
        basis: estimate.basis,
    }
}

fn refuse_scalar(
    fills: &[PendingFill<'_>],
    hazard: &str,
    figure: &str,
    field: &str,
    value: &str,
    estimate_name: &str,
) -> Result<(), String> {
    refuse_earlier(fills, hazard, figure, field, estimate_name, false, true)?;
    Err(format!(
        "{estimate_name} gives {} {value}, which the PDK answers: its own figure always wins",
        where_text(hazard, figure, field),
    ))
}

fn refuse_list(
    fills: &[PendingFill<'_>],
    hazard: &str,
    figure: &str,
    field: &str,
    items: &[String],
    estimate_name: &str,
) -> Result<(), String> {
    refuse_earlier(fills, hazard, figure, field, estimate_name, false, true)?;
    let rendered = items
        .iter()
        .map(|s| quoted(s))
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "{estimate_name} gives {} [{rendered}], a list that the PDK answers: an estimate fills \
         only figures that it leaves out",
        where_text(hazard, figure, field),
    ))
}

fn refuse_int_list(
    fills: &[PendingFill<'_>],
    hazard: &str,
    figure: &str,
    field: &str,
    items: &[i64],
    estimate_name: &str,
) -> Result<(), String> {
    refuse_earlier(fills, hazard, figure, field, estimate_name, false, true)?;
    let rendered = items
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "{estimate_name} gives {} [{rendered}], a list that the PDK answers: an estimate fills \
         only figures that it leaves out",
        where_text(hazard, figure, field),
    ))
}

fn join_path(base: &str, step: &str) -> String {
    if base.is_empty() {
        step.to_string()
    } else if step.is_empty() {
        base.to_string()
    } else {
        format!("{base}: {step}")
    }
}

fn merge_quantity(
    fills: &[PendingFill<'_>],
    hazard: &str,
    path: &str,
    field: &str,
    mine: Option<&Quantity>,
    given: &Quantity,
    estimate_name: &str,
) -> Result<(), String> {
    refuse_earlier(fills, hazard, path, field, estimate_name, false, true)?;
    let nested = join_path(path, field);
    if let Some(value) = given.value {
        return refuse_scalar(
            fills,
            hazard,
            &nested,
            "value",
            &format_py_float(value),
            estimate_name,
        );
    }
    if let Some(unit) = &given.unit {
        let same = !nested.is_empty()
            && mine
                .and_then(|q| q.unit.as_deref())
                .is_some_and(|u| u == unit.as_str());
        if !same {
            return refuse_scalar(fills, hazard, &nested, "unit", &quoted(unit), estimate_name);
        }
    }
    Ok(())
}

fn merge_size_limits(
    fills: &[PendingFill<'_>],
    hazard: &str,
    path: &str,
    given: &SizeLimits,
    estimate_name: &str,
) -> Result<(), String> {
    if !given.widths_nm.is_empty() {
        return refuse_int_list(
            fills,
            hazard,
            path,
            "widths_nm",
            &given.widths_nm,
            estimate_name,
        );
    }
    for (name, value) in [
        ("min_width_nm", given.min_width_nm),
        ("max_width_nm", given.max_width_nm),
        ("min_length_nm", given.min_length_nm),
        ("max_length_nm", given.max_length_nm),
        ("min_area_nm2", given.min_area_nm2),
        ("max_area_nm2", given.max_area_nm2),
    ] {
        if value != 0 {
            return refuse_scalar(fills, hazard, path, name, &value.to_string(), estimate_name);
        }
    }
    Ok(())
}

fn class_sizes_key(entry: &ClassSizes) -> String {
    [entry.device_class.as_str(), entry.source.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(": ")
}

fn merge_class_sizes_list(
    fills: &[PendingFill<'_>],
    hazard: &str,
    field: &str,
    mine_list: &[ClassSizes],
    given_list: &[ClassSizes],
    estimate_name: &str,
) -> Result<(), String> {
    if given_list.is_empty() {
        return Ok(());
    }
    refuse_earlier(fills, hazard, "", field, estimate_name, false, true)?;
    for given in given_list {
        let key = class_sizes_key(given);
        let Some(mine) = mine_list.iter().find(|entry| class_sizes_key(entry) == key) else {
            return Err(format!(
                "{estimate_name} gives {} {key}, which the PDK doesn't",
                where_text(hazard, "", field),
            ));
        };
        if !given.device_class.is_empty() && mine.device_class != given.device_class {
            return refuse_scalar(
                fills,
                hazard,
                &key,
                "device_class",
                &quoted(&given.device_class),
                estimate_name,
            );
        }
        match &given.allowed {
            Some(Allowed::ModelBins(v)) => {
                let rendered = if *v { "True" } else { "False" };
                return refuse_scalar(fills, hazard, &key, "model_bins", rendered, estimate_name);
            }
            Some(Allowed::Sizes(given_sizes)) => {
                refuse_earlier(fills, hazard, &key, "sizes", estimate_name, false, true)?;
                let nested = join_path(&key, "sizes");
                merge_size_limits(fills, hazard, &nested, given_sizes, estimate_name)?;
            }
            Some(Allowed::Unchecked(given_un)) => {
                refuse_earlier(fills, hazard, &key, "unchecked", estimate_name, false, true)?;
                let nested = join_path(&key, "unchecked");
                if !given_un.reason.is_empty() {
                    let same = matches!(&mine.allowed, Some(Allowed::Unchecked(u)) if u.reason == given_un.reason);
                    if !same {
                        return refuse_scalar(
                            fills,
                            hazard,
                            &nested,
                            "reason",
                            &quoted(&given_un.reason),
                            estimate_name,
                        );
                    }
                }
            }
            None => {}
        }
        if !given.source.is_empty() && mine.source != given.source {
            return refuse_scalar(
                fills,
                hazard,
                &key,
                "source",
                &quoted(&given.source),
                estimate_name,
            );
        }
    }
    Ok(())
}

/// Trait implemented by each of the twelve fillable hazard messages on
/// `SignoffToolConfig`.
trait SignoffHazard: Message + Default + Clone {
    type Limits;

    fn answer_kind(&self) -> Option<&'static str>;
    fn stray_fields(&self) -> Vec<&'static str>;
    fn limits(&self) -> Option<&Self::Limits>;
    fn merge_limits(
        hazard: &str,
        mine: &Self::Limits,
        given: &Self::Limits,
        estimate_name: &str,
        fills: &[PendingFill<'_>],
    ) -> Result<(), String>;
}

macro_rules! impl_simple_hazard {
    ($ty:ty, $mod_name:ident, $limits_ty:ty, |$hazard:ident, $mine:ident, $given:ident, $est:ident, $fills:ident| $merge:block) => {
        impl SignoffHazard for $ty {
            type Limits = $limits_ty;

            fn answer_kind(&self) -> Option<&'static str> {
                match &self.answer {
                    Some(signoff_rust_proto::ledare::$mod_name::Answer::Limits(_)) => {
                        Some("limits")
                    }
                    Some(signoff_rust_proto::ledare::$mod_name::Answer::Deck(_)) => Some("deck"),
                    Some(signoff_rust_proto::ledare::$mod_name::Answer::Unchecked(_)) => {
                        Some("unchecked")
                    }
                    None => None,
                }
            }

            fn stray_fields(&self) -> Vec<&'static str> {
                let mut stray = Vec::new();
                match &self.answer {
                    Some(signoff_rust_proto::ledare::$mod_name::Answer::Deck(_)) => {
                        stray.push("deck")
                    }
                    Some(signoff_rust_proto::ledare::$mod_name::Answer::Unchecked(_)) => {
                        stray.push("unchecked")
                    }
                    _ => {}
                }
                if self.guideline {
                    stray.push("guideline");
                }
                if !self.source.is_empty() {
                    stray.push("source");
                }
                stray
            }

            fn limits(&self) -> Option<&Self::Limits> {
                match &self.answer {
                    Some(signoff_rust_proto::ledare::$mod_name::Answer::Limits(l)) => Some(l),
                    _ => None,
                }
            }

            fn merge_limits(
                $hazard: &str,
                $mine: &Self::Limits,
                $given: &Self::Limits,
                $est: &str,
                $fills: &[PendingFill<'_>],
            ) -> Result<(), String> {
                $merge
            }
        }
    };
}

impl_simple_hazard!(
    WellBias,
    well_bias,
    WellBiasRules,
    |hazard, _mine, given, est, fills| {
        if !given.n_well.is_empty() {
            return refuse_scalar(fills, hazard, "", "n_well", &quoted(&given.n_well), est);
        }
        if !given.substrate.is_empty() {
            return refuse_scalar(
                fills,
                hazard,
                "",
                "substrate",
                &quoted(&given.substrate),
                est,
            );
        }
        Ok(())
    }
);

impl_simple_hazard!(
    TapContacts,
    tap_contacts,
    TapContactArea,
    |hazard, _mine, given, est, fills| {
        if given.at_least_fraction.to_bits() != 0 {
            return refuse_scalar(
                fills,
                hazard,
                "",
                "at_least_fraction",
                &format_py_float(given.at_least_fraction),
                est,
            );
        }
        Ok(())
    }
);

impl SignoffHazard for ContactCoverage {
    type Limits = ContactCoverageRules;

    fn answer_kind(&self) -> Option<&'static str> {
        match &self.answer {
            Some(signoff_rust_proto::ledare::contact_coverage::Answer::Limits(_)) => Some("limits"),
            Some(signoff_rust_proto::ledare::contact_coverage::Answer::Deck(_)) => Some("deck"),
            Some(signoff_rust_proto::ledare::contact_coverage::Answer::Unchecked(_)) => {
                Some("unchecked")
            }
            None => None,
        }
    }

    fn stray_fields(&self) -> Vec<&'static str> {
        let mut stray = Vec::new();
        match &self.answer {
            Some(signoff_rust_proto::ledare::contact_coverage::Answer::Deck(_)) => {
                stray.push("deck")
            }
            Some(signoff_rust_proto::ledare::contact_coverage::Answer::Unchecked(_)) => {
                stray.push("unchecked")
            }
            _ => {}
        }
        if self.guideline {
            stray.push("guideline");
        }
        if !self.source.is_empty() {
            stray.push("source");
        }
        if !self.purposes.is_empty() {
            stray.push("purposes");
        }
        stray
    }

    fn limits(&self) -> Option<&Self::Limits> {
        match &self.answer {
            Some(signoff_rust_proto::ledare::contact_coverage::Answer::Limits(l)) => Some(l),
            _ => None,
        }
    }

    fn merge_limits(
        hazard: &str,
        mine: &Self::Limits,
        given: &Self::Limits,
        est: &str,
        fills: &[PendingFill<'_>],
    ) -> Result<(), String> {
        if given.diffusion_without_contact_nm != 0 {
            return refuse_scalar(
                fills,
                hazard,
                "",
                "diffusion_without_contact_nm",
                &given.diffusion_without_contact_nm.to_string(),
                est,
            );
        }
        if !given.conductors.is_empty() {
            refuse_earlier(fills, hazard, "", "conductors", est, false, true)?;
            for entry in &given.conductors {
                if !mine.conductors.iter().any(|m| m.layer == entry.layer) {
                    return Err(format!(
                        "{est} gives {} {}, which the PDK doesn't",
                        where_text(hazard, "", "conductors"),
                        entry.layer,
                    ));
                }
                if entry.at_most_squares.to_bits() != 0 {
                    return refuse_scalar(
                        fills,
                        hazard,
                        &entry.layer,
                        "at_most_squares",
                        &format_py_float(entry.at_most_squares),
                        est,
                    );
                }
            }
        }
        Ok(())
    }
}

impl_simple_hazard!(
    RedundantCuts,
    redundant_cuts,
    RedundantCutRules,
    |hazard, _mine, given, est, fills| {
        if !given.cuts.is_empty() {
            return refuse_list(fills, hazard, "", "cuts", &given.cuts, est);
        }
        Ok(())
    }
);

impl_simple_hazard!(
    DeviceSizes,
    device_sizes,
    DeviceSizeLimits,
    |hazard, mine, given, est, fills| {
        merge_class_sizes_list(fills, hazard, "mosfets", &mine.mosfets, &given.mosfets, est)?;
        merge_class_sizes_list(
            fills,
            hazard,
            "resistors",
            &mine.resistors,
            &given.resistors,
            est,
        )?;
        merge_class_sizes_list(
            fills,
            hazard,
            "capacitors",
            &mine.capacitors,
            &given.capacitors,
            est,
        )?;
        merge_class_sizes_list(fills, hazard, "diodes", &mine.diodes, &given.diodes, est)?;
        Ok(())
    }
);

impl_simple_hazard!(
    MosCapacitorArea,
    mos_capacitor_area,
    MosCapacitorAreaLimit,
    |hazard, mine, given, est, fills| {
        if let Some(given_qty) = given.at_most.as_option() {
            merge_quantity(
                fills,
                hazard,
                "",
                "at_most",
                mine.at_most.as_option(),
                given_qty,
                est,
            )?;
        }
        Ok(())
    }
);

impl_simple_hazard!(
    SpeedCriticalFanout,
    speed_critical_fanout,
    FanoutLimit,
    |hazard, _mine, given, est, fills| {
        if given.at_most != 0 {
            return refuse_scalar(
                fills,
                hazard,
                "",
                "at_most",
                &given.at_most.to_string(),
                est,
            );
        }
        Ok(())
    }
);

impl_simple_hazard!(
    ButtedTaps,
    butted_taps,
    ButtedTapRules,
    |hazard, _mine, given, est, fills| {
        if !given.rule.is_empty() {
            return refuse_scalar(fills, hazard, "", "rule", &quoted(&given.rule), est);
        }
        Ok(())
    }
);

impl_simple_hazard!(
    GuardRings,
    guard_rings,
    GuardRingRules,
    |hazard, _mine, given, est, fills| {
        if !given.contacts.is_empty() {
            return refuse_scalar(fills, hazard, "", "contacts", &quoted(&given.contacts), est);
        }
        if !given.room.is_empty() {
            return refuse_scalar(fills, hazard, "", "room", &quoted(&given.room), est);
        }
        Ok(())
    }
);

impl_simple_hazard!(
    RoutingOverResistors,
    routing_over_resistors,
    ResistorClasses,
    |hazard, _mine, given, est, fills| {
        if !given.classes.is_empty() {
            return refuse_list(fills, hazard, "", "classes", &given.classes, est);
        }
        Ok(())
    }
);

impl_simple_hazard!(
    UShapedDiffusion,
    u_shaped_diffusion,
    UShapedDiffusionRule,
    |hazard, _mine, given, est, fills| {
        if !given.rule.is_empty() {
            return refuse_scalar(fills, hazard, "", "rule", &quoted(&given.rule), est);
        }
        Ok(())
    }
);

impl_simple_hazard!(
    SourceTapDistance,
    source_tap_distance,
    SourceTapRule,
    |hazard, _mine, given, est, fills| {
        if !given.rule.is_empty() {
            return refuse_scalar(fills, hazard, "", "rule", &quoted(&given.rule), est);
        }
        Ok(())
    }
);

fn fill_signoff_hazard<'a, H: SignoffHazard>(
    hazard: &'static str,
    mine_slot: &mut MessageField<H, Inline<H>>,
    given: &H,
    meta: EstimateMeta<'a>,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let mine_which = mine_slot.as_option().and_then(H::answer_kind);
    if !matches!(mine_which, Some("unchecked" | "limits")) {
        refuse_earlier(fills, hazard, "", "", meta.name, false, true)?;
    }
    let Some(which) = mine_which else {
        return Err(format!(
            "{} gives {hazard}, which the PDK doesn't answer: an estimate fills an answer that \
             the PDK leaves unchecked, with why",
            meta.name
        ));
    };
    let given_which = given.answer_kind();
    if matches!(given_which, None | Some("unchecked")) {
        return Err(format!(
            "{} gives {hazard} as {}: an estimate gives a figure or a rule",
            meta.name,
            given_which.unwrap_or("nothing"),
        ));
    }
    match which {
        "unchecked" => {
            refuse_earlier(fills, hazard, "", "", meta.name, true, false)?;
            *mine_slot = MessageField::some(given.clone());
            fills.push(PendingFill {
                hazard,
                figure: String::new(),
                field: String::new(),
                meta,
            });
            Ok(())
        }
        "limits" => {
            let stray = given.stray_fields();
            if !stray.is_empty() {
                refuse_earlier(fills, hazard, "", "", meta.name, false, true)?;
                return Err(format!(
                    "{} gives {hazard}'s {}, which the PDK answers by its figures: an estimate \
                     fills only figures that it leaves out",
                    meta.name,
                    stray.join(", "),
                ));
            }
            let mine_limits = mine_slot
                .as_option()
                .and_then(H::limits)
                .expect("matched limits");
            let given_limits = given.limits().expect("checked non-limits above");
            H::merge_limits(hazard, mine_limits, given_limits, meta.name, fills)
        }
        other => Err(format!(
            "{} gives {hazard}, which the PDK answers by {other}: an estimate fills only what it \
             leaves out, and the PDK's own figure always wins",
            meta.name
        )),
    }
}

/// The sign-off tool's configuration `config`, a PDK's own file, with each
/// figure of its hazards that it leaves out filled from `estimated`
/// (`check_estimates.filled`), and the fill's records in its `fills`, in the
/// fill's order. Refuses a `config` that holds fills of its own.
pub fn fill_signoff_tool(
    config: &SignoffToolConfig,
    estimated: &[PdkEstimate],
) -> Result<SignoffToolConfig, String> {
    if !config.fills.is_empty() {
        return Err(
            "the sign-off tool's configuration holds fills of its own: its `fills` are the \
             estimates' records, which only the fill writes"
                .to_string(),
        );
    }
    let mut found = config.clone();
    let mut pending: Vec<PendingFill<'_>> = Vec::new();
    for estimate in estimated {
        let Some(Fills::Signoff(signoff)) = &estimate.fills else {
            return Err(format!(
                "{} is no estimate of a check's figures",
                estimate.name
            ));
        };
        let meta = meta_of_pdk_estimate(estimate);
        let HazardAnswers {
            antenna,
            tap_distance,
            well_bias,
            voltages,
            resistor_currents,
            high_voltage_wells,
            electromigration,
            tap_contacts,
            contact_coverage,
            redundant_cuts,
            aging,
            stress_migration,
            density_gradients,
            self_heating,
            substrate_injection,
            matching,
            preferred_resistor_currents,
            matched_cuts,
            device_sizes,
            poly_currents,
            narrow_poly,
            mos_capacitor_area,
            hot_carriers,
            speed_critical_fanout,
            butted_taps,
            diode_bias,
            guard_rings,
            routing_over_resistors,
            u_shaped_diffusion,
            source_tap_distance,
            __buffa_unknown_fields: _,
        } = &**signoff;
        // In ascending proto field-number order, as Python's `ListFields()`.
        let fields: [(&str, bool); 30] = [
            ("antenna", antenna.is_set()),
            ("tap_distance", tap_distance.is_set()),
            ("well_bias", well_bias.is_set()),
            ("voltages", voltages.is_set()),
            ("resistor_currents", resistor_currents.is_set()),
            ("high_voltage_wells", high_voltage_wells.is_set()),
            ("electromigration", electromigration.is_set()),
            ("tap_contacts", tap_contacts.is_set()),
            ("contact_coverage", contact_coverage.is_set()),
            ("redundant_cuts", redundant_cuts.is_set()),
            ("aging", aging.is_set()),
            ("stress_migration", stress_migration.is_set()),
            ("density_gradients", density_gradients.is_set()),
            ("self_heating", self_heating.is_set()),
            ("substrate_injection", substrate_injection.is_set()),
            ("matching", matching.is_set()),
            (
                "preferred_resistor_currents",
                preferred_resistor_currents.is_set(),
            ),
            ("matched_cuts", matched_cuts.is_set()),
            ("device_sizes", device_sizes.is_set()),
            ("poly_currents", poly_currents.is_set()),
            ("narrow_poly", narrow_poly.is_set()),
            ("mos_capacitor_area", mos_capacitor_area.is_set()),
            ("hot_carriers", hot_carriers.is_set()),
            ("speed_critical_fanout", speed_critical_fanout.is_set()),
            ("butted_taps", butted_taps.is_set()),
            ("diode_bias", diode_bias.is_set()),
            ("guard_rings", guard_rings.is_set()),
            ("routing_over_resistors", routing_over_resistors.is_set()),
            ("u_shaped_diffusion", u_shaped_diffusion.is_set()),
            ("source_tap_distance", source_tap_distance.is_set()),
        ];
        if !fields.iter().any(|(_, set)| *set) {
            return Err(format!(
                "{} fills nothing: it gives no hazard's answer",
                estimate.name
            ));
        }
        for (field_name, set) in fields {
            if !set {
                continue;
            }
            if field_name == "tap_distance" || field_name == "matched_cuts" {
                return Err(format!(
                    "{} gives {field_name}, by whose figures the rows draw: no estimate fills a \
                     figure that drawing reads, so that no layout depends on one",
                    estimate.name
                ));
            }
            match field_name {
                "well_bias" => fill_signoff_hazard(
                    "well_bias",
                    &mut found.well_bias,
                    well_bias.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "tap_contacts" => fill_signoff_hazard(
                    "tap_contacts",
                    &mut found.tap_contacts,
                    tap_contacts.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "contact_coverage" => fill_signoff_hazard(
                    "contact_coverage",
                    &mut found.contact_coverage,
                    contact_coverage.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "redundant_cuts" => fill_signoff_hazard(
                    "redundant_cuts",
                    &mut found.redundant_cuts,
                    redundant_cuts.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "device_sizes" => fill_signoff_hazard(
                    "device_sizes",
                    &mut found.device_sizes,
                    device_sizes.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "mos_capacitor_area" => fill_signoff_hazard(
                    "mos_capacitor_area",
                    &mut found.mos_capacitor_area,
                    mos_capacitor_area.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "speed_critical_fanout" => fill_signoff_hazard(
                    "speed_critical_fanout",
                    &mut found.speed_critical_fanout,
                    speed_critical_fanout.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "butted_taps" => fill_signoff_hazard(
                    "butted_taps",
                    &mut found.butted_taps,
                    butted_taps.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "guard_rings" => fill_signoff_hazard(
                    "guard_rings",
                    &mut found.guard_rings,
                    guard_rings.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "routing_over_resistors" => fill_signoff_hazard(
                    "routing_over_resistors",
                    &mut found.routing_over_resistors,
                    routing_over_resistors.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "u_shaped_diffusion" => fill_signoff_hazard(
                    "u_shaped_diffusion",
                    &mut found.u_shaped_diffusion,
                    u_shaped_diffusion.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                "source_tap_distance" => fill_signoff_hazard(
                    "source_tap_distance",
                    &mut found.source_tap_distance,
                    source_tap_distance.as_option().expect("set"),
                    meta,
                    &mut pending,
                )?,
                _ => {
                    return Err(format!(
                        "{} gives {field_name}, which these answers lack",
                        estimate.name
                    ));
                }
            }
        }
    }
    for fill in &pending {
        found.fills.push(record_of(
            fill.hazard,
            &fill.figure,
            &fill.field,
            fill.meta,
        )?);
    }
    Ok(found)
}

fn parse_pdk_estimate(pdk: &str, path: &Path) -> Result<PdkEstimate, String> {
    let bytes = read_bytes(path)?;
    let _ = build_decode::decode::<PdkEstimate>(&bytes).map_err(|e| {
        format!(
            "{}: failed to decode ledare.PdkEstimate: {e}",
            path.display()
        )
    })?;
    build_decode::options()
        .with_unknown_field_limit(0)
        .decode_from_slice::<PdkEstimate>(&bytes)
        .map_err(|_| {
            format!(
                "{pdk}'s estimate {} has fields that a PdkEstimate doesn't carry: read it as a \
                 PdkEstimate, in a program that loads the sign-off file",
                estimate_name_from_path(pdk, path)
            )
        })
}

fn run(argv: &[OsString]) -> Result<(), String> {
    let table = Table {
        commands: &[],
        options: &options,
    };
    let parsed = match parse_table(PROGRAM, table, STYLE, argv) {
        Ok(parsed) => parsed,
        Err(refused) => {
            eprint!("{}", refused.printed());
            std::process::exit(2);
        }
    };
    let descriptor_path =
        PathBuf::from(parsed.path("--descriptor").expect("required --descriptor"));
    let out_path = PathBuf::from(parsed.path("--out").expect("required --out"));
    let signoff_tool_path = parsed.path("--signoff-tool").map(PathBuf::from);
    let taken_path = parsed.path("--taken-estimates").map(PathBuf::from);
    let paths = |name: &str| -> Vec<PathBuf> {
        parsed.paths(name).into_iter().map(PathBuf::from).collect()
    };
    let estimate_paths = paths("--estimate");
    let planned_paths = paths("--planned");

    let descriptor: Pdk = decode_strict(&descriptor_path, &read_bytes(&descriptor_path)?, "Pdk")?;

    let bytes = if let Some(config_path) = signoff_tool_path {
        if !planned_paths.is_empty() || taken_path.is_some() {
            return Err(
                "the sign-off tool's configuration is filled from the estimates of its own \
                 hazards alone: --planned and --taken-estimates are the pools' answers'"
                    .to_string(),
            );
        }
        let config: SignoffToolConfig = decode_strict(
            &config_path,
            &read_bytes(&config_path)?,
            "SignoffToolConfig",
        )?;
        let mut estimated = Vec::with_capacity(estimate_paths.len());
        for path in &estimate_paths {
            estimated.push(parse_pdk_estimate(&descriptor.name, path)?);
        }
        fill_signoff_tool(&config, &estimated)?.encode_to_vec()
    } else {
        let taken_bytes = match &taken_path {
            Some(path) => Some(read_bytes(path)?),
            None => None,
        };
        let (declined, overrides) = taken_of(taken_path.as_deref(), taken_bytes.as_deref())?;
        let planned = planned_estimates::parts(&descriptor.name, &planned_paths)?;
        let checked = planned_estimates::parts(&descriptor.name, &estimate_paths)?;
        planned_estimates::take_descriptor(&descriptor, &planned, &checked, &declined, &overrides)?
            .encode_to_vec()
    };

    std::fs::write(&out_path, bytes).map_err(|e| format!("{}: {e}", out_path.display()))
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    if let Err(err) = run(&argv) {
        eprintln!("{PROGRAM}: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[path = "answers_tests.rs"]
mod tests;
