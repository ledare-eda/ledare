// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Helpers for the `child_forms` tree of a target with `pex_overrides`, shared across
//! `results`, `summary`, `results_html` and `live` so the view, its JSON,
//! its static fallback and its plain-text summary state the same tally,
//! child records, nested trees and undrawn-wiring note.

use std::collections::BTreeMap;

use buffa::EnumValue;
use spec_report_rust_proto::ledare::{ChildForm as ReportChildForm, child_form, pex};

use crate::proto;

/// Converts `SpecReport.child_forms` recursively into the view's proto form.
pub fn from_report(forms: &[ReportChildForm]) -> Vec<proto::ChildForm> {
    forms
        .iter()
        .map(|entry| {
            // A child simulated with less of its extracted wiring is said to
            // be, by the level that its target's `pex_overrides` names.
            let level = |level: EnumValue<pex::Level>| match level.as_known() {
                Some(pex::Level::REDUCED) => "reduced",
                Some(pex::Level::AGGRESSIVELY_REDUCED) => "aggressively_reduced",
                Some(pex::Level::CAPACITANCE_ONLY) => "capacitance_only",
                Some(pex::Level::FULL) => "extracted",
                Some(pex::Level::LEVEL_UNSPECIFIED) | None => "",
            };
            let (form, requested) = match (entry.form.as_known(), entry.pex.as_option()) {
                (Some(child_form::Form::EXTRACTED), Some(pex)) => {
                    (level(pex.used), level(pex.stated))
                }
                (Some(child_form::Form::EXTRACTED), None) => ("extracted", ""),
                (Some(child_form::Form::SCHEMATIC), _) => ("schematic", ""),
                _ => ("", ""),
            };
            proto::ChildForm {
                field: entry.field.clone(),
                target: entry.target.clone(),
                form: form.to_string(),
                requested_form: requested.to_string(),
                module: entry.module.clone(),
                lvs_cell: entry.lvs_cell.clone(),
                lvs_gds_sha256: entry.lvs_gds_sha256.clone(),
                resting: entry.resting.clone(),
                children: from_report(&entry.children),
                unplaced: entry.unplaced,
                ..Default::default()
            }
        })
        .collect()
}

/// The actual model first, with the original request on a fallback.
pub fn label(entry: &proto::ChildForm) -> String {
    if !entry.unplaced && !entry.requested_form.is_empty() && entry.requested_form != entry.form {
        format!("{} (requested {})", entry.form, entry.requested_form)
    } else {
        entry.form.clone()
    }
}

/// A reduced model still identifies the LVS of the source layout.
pub fn from_layout(entry: &proto::ChildForm) -> bool {
    matches!(
        entry.form.as_str(),
        "extracted" | "reduced" | "aggressively_reduced" | "capacitance_only"
    )
}

/// Compact tally of direct children by form (e.g. `"2 extracted"`,
/// `"1 schematic, 2 extracted"`, `"1 extracted, 1 unplaced"`). Grows with
/// the distinct forms present rather than the number of children.
pub fn tally(forms: &[proto::ChildForm]) -> String {
    let mut schematic = 0usize;
    let mut extracted = 0usize;
    let mut other: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unplaced = 0usize;
    for entry in forms {
        if entry.unplaced {
            unplaced += 1;
            continue;
        }
        match entry.form.as_str() {
            "schematic" => schematic += 1,
            "extracted" => extracted += 1,
            "" => {}
            name => *other.entry(name).or_insert(0) += 1,
        }
    }
    let mut parts = Vec::new();
    if schematic > 0 {
        parts.push(format!("{schematic} schematic"));
    }
    if extracted > 0 {
        parts.push(format!("{extracted} extracted"));
    }
    for (name, count) in other {
        parts.push(format!("{count} {name}"));
    }
    if unplaced > 0 {
        parts.push(format!("{unplaced} unplaced"));
    }
    parts.join(", ")
}

/// Strips a trailing canonical `_<12 lowercase hex>` suffix from `module`.
fn strip_canonical_hash(module: &str) -> &str {
    let Some((prefix, suffix)) = module.rsplit_once('_') else {
        return module;
    };
    if !prefix.is_empty()
        && suffix.len() == 12
        && suffix
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        prefix
    } else {
        module
    }
}

/// What isn't drawn at one level of a spliced tree: extracted from `resting`
/// where the splice wrote it (`"...; the wiring between <base>'s children
/// isn't drawn"`), else derived from `module` (stripping a canonical hash) or
/// `fallback`.
pub fn unwired_note(resting: &[String], module: &str, fallback: &str) -> String {
    for line in resting {
        if let Some((_, tail)) = line.rsplit_once("; ") {
            let trimmed = tail.trim();
            if trimmed.ends_with("isn't drawn") {
                return trimmed.to_string();
            }
        }
        let trimmed = line.trim();
        if trimmed.starts_with("the wiring between ") && trimmed.ends_with("isn't drawn") {
            return trimmed.to_string();
        }
    }
    let base = if !module.is_empty() {
        strip_canonical_hash(module)
    } else {
        fallback
    };
    format!("the wiring between {base}'s children isn't drawn")
}

/// Resolves the undrawn-wiring note of `results`: its stored field where set,
/// else derived from its notes, module name, or `block`.
pub fn results_unwired(results: &proto::Results, block: &str) -> String {
    if !results.child_forms_unwired.is_empty() {
        return results.child_forms_unwired.clone();
    }
    unwired_note(&results.notes, &results.module, block)
}

/// First 12 characters of a hex digest, matching canonical module hashes.
pub fn short_hash(digest: &str) -> &str {
    let end = digest
        .char_indices()
        .nth(12)
        .map_or(digest.len(), |(idx, _)| idx);
    &digest[..end]
}

/// LVS evidence for the source layout of a placed child.
pub fn lvs_detail(entry: &proto::ChildForm) -> String {
    let mut details = Vec::new();
    if !entry.lvs_cell.is_empty() {
        details.push(format!("cell {}", entry.lvs_cell));
    }
    if !entry.lvs_gds_sha256.is_empty() {
        details.push(format!("GDS {}", short_hash(&entry.lvs_gds_sha256)));
    }
    let status = match entry.form.as_str() {
        "reduced" | "aggressively_reduced" | "capacitance_only" => "Source layout passes LVS",
        _ => "LVS passes",
    };
    if details.is_empty() {
        status.to_owned()
    } else {
        format!("{status} ({})", details.join(", "))
    }
}

/// Detail text for an unplaced child field on `pdk`.
pub fn unplaced_detail(pdk: &str) -> String {
    if pdk.is_empty() {
        "not placed on this process".to_string()
    } else {
        format!("not placed on {pdk}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cf(field: &str, form: &str, unplaced: bool) -> proto::ChildForm {
        proto::ChildForm {
            field: field.into(),
            target: format!("//blocks/{field}:{field}"),
            form: form.into(),
            unplaced,
            ..Default::default()
        }
    }

    #[test]
    fn every_reduced_form_keeps_the_source_layout() {
        use spec_report_rust_proto::ledare::Pex;
        let children = [
            pex::Level::REDUCED,
            pex::Level::AGGRESSIVELY_REDUCED,
            pex::Level::CAPACITANCE_ONLY,
        ]
        .map(|level| ReportChildForm {
            form: child_form::Form::EXTRACTED.into(),
            pex: buffa::MessageField::some(Pex {
                stated: pex::Level::AGGRESSIVELY_REDUCED.into(),
                used: level.into(),
                ..Default::default()
            }),
            lvs_gds_sha256: "abc".into(),
            ..Default::default()
        });
        let converted = from_report(&children);
        assert!(
            converted
                .iter()
                .all(|c| from_layout(c) && c.lvs_gds_sha256 == "abc")
        );
        assert_eq!(
            tally(&converted),
            "1 aggressively_reduced, 1 capacitance_only, 1 reduced"
        );
        assert_eq!(
            label(&converted[0]),
            "reduced (requested aggressively_reduced)"
        );
        for entry in &converted {
            assert_eq!(lvs_detail(entry), "Source layout passes LVS (GDS abc)");
        }
        assert!(!from_layout(&cf("child", "schematic", false)));
    }

    #[test]
    fn tally_grows_with_distinct_forms_not_children() {
        assert_eq!(tally(&[]), "");
        assert_eq!(
            tally(&[
                cf("first", "extracted", false),
                cf("second", "extracted", false)
            ]),
            "2 extracted"
        );
        assert_eq!(
            tally(&[
                cf("sub", "schematic", false),
                cf("a", "extracted", false),
                cf("b", "extracted", false),
            ]),
            "1 schematic, 2 extracted"
        );
        assert_eq!(
            tally(&[cf("a", "extracted", false), cf("spare", "extracted", true)]),
            "1 extracted, 1 unplaced"
        );
        let many: Vec<_> = (0..16)
            .map(|i| cf(&format!("c{i}"), "extracted", false))
            .collect();
        assert_eq!(tally(&many), "16 extracted");
    }

    #[test]
    fn unwired_note_reads_resting_clause_or_strips_canonical_hash() {
        assert_eq!(
            unwired_note(
                &[
                    "with first and second as extracted from their layouts; the wiring between buffer's children isn't drawn".into()
                ],
                "buffer_0123456789ab",
                "buffer_stages_extracted",
            ),
            "the wiring between buffer's children isn't drawn"
        );
        assert_eq!(
            unwired_note(&[], "buffer_0123456789ab", "buffer_stages_extracted"),
            "the wiring between buffer's children isn't drawn"
        );
        assert_eq!(
            unwired_note(&[], "", "buffer"),
            "the wiring between buffer's children isn't drawn"
        );
    }

    #[test]
    fn lvs_and_unplaced_details_format_cleanly() {
        let mut entry = cf("first", "extracted", false);
        assert_eq!(lvs_detail(&entry), "LVS passes");
        entry.lvs_cell = "inverter".into();
        assert_eq!(lvs_detail(&entry), "LVS passes (cell inverter)");
        entry.lvs_gds_sha256 =
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into();
        assert_eq!(
            lvs_detail(&entry),
            "LVS passes (cell inverter, GDS 0123456789ab)"
        );
        assert_eq!(unplaced_detail("sky130A"), "not placed on sky130A");
        assert_eq!(unplaced_detail(""), "not placed on this process");
    }

    #[test]
    fn from_report_preserves_nested_children_recursively() {
        let nested = ReportChildForm {
            field: "sub".into(),
            target: "//pkg:sub".into(),
            form: child_form::Form::SCHEMATIC.into(),
            module: "sub_0123456789ab".into(),
            resting: vec![
                "with leaf as extracted from its layout; the wiring between sub's children isn't drawn"
                    .into(),
            ],
            children: vec![ReportChildForm {
                field: "leaf".into(),
                target: "//blocks/inv:inv".into(),
                form: child_form::Form::EXTRACTED.into(),
                module: "inv_abcdef012345_extracted".into(),
                lvs_cell: "inv".into(),
                lvs_gds_sha256: "abcdef0123456789".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let converted = from_report(&[nested]);
        assert_eq!(converted.len(), 1);
        assert_eq!(converted[0].form, "schematic");
        assert_eq!(converted[0].children.len(), 1);
        assert_eq!(converted[0].children[0].form, "extracted");
        assert_eq!(converted[0].children[0].lvs_cell, "inv");
    }
}
