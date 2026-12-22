// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Single authoritative sign-off taxonomy for Ledare's relaxed-geometry checks.
//!
//! Each relaxed-geometry finding kind (`RelaxedKind`, defined in
//! `ledare/layout/cell.proto`) and each native-row relaxation figure
//! (`RowsKind`) has one metadata record here, shared across the DRC/sign-off
//! judge (`guidelines.rs`, `inheritance.rs`), the sign-off table composer
//! (`signoff_table::relaxed`, `signoff_table::lines`), and the sign-off table
//! consistency gate (`signoff_table::gate`).
//!
//! PDK-neutral naming (`RelaxedSpec`, `RowsSpec`, `RowsKind`) keeps the
//! internal taxonomy independent of GF180MCU's historical `G13` ledger ID while
//! preserving the existing user-facing check keys (`"g13"`, `"g13_end_cap"`,
//! `"g13_enclosure"`, `"g13_space"`, `"rows_poly"`, `"rows_diff"`) and decline
//! prefixes (`"G13_*"`).

use buffa::EnumValue;
use cell_rust_proto::ledare::RelaxedKind;

/// Metadata for one relaxed-geometry finding kind (`G13Line.kind`), shared by
/// the sign-off judge, the sign-off table composer, and the table gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelaxedSpec {
    /// Wire enum value identifying this finding kind.
    pub kind: RelaxedKind,
    /// Built-in sign-off table line key (must be reserved in
    /// `ledare/pdk_checks.bzl`'s `RESERVED_CHECK_KEYS`).
    pub table_key: &'static str,
    /// Prefix for `G13` decline output keys (`format!("{decline_prefix}{layer}")`).
    pub decline_prefix: &'static str,
    /// Layout relaxation statement name that accepts this finding kind.
    pub statement: &'static str,
    /// Judge error prose fragment (`"G13: <n> {judge_prose} and no ..."`).
    pub judge_prose: &'static str,
    /// Sign-off table line title.
    pub title: &'static str,
    /// What minimum figure the relaxed threshold raises.
    pub least: &'static str,
    /// Singular noun for one finding in table prose.
    pub one: &'static str,
    /// Plural noun for multiple findings in table prose.
    pub many: &'static str,
    /// Outcome-acceptance phrase (`"<n> <one|many> {left}: <why>"`).
    pub left: &'static str,
    /// Unexplained-finding phrase (`"<n> <one|many> {unexplained_room} and no recorded outcome"`).
    pub unexplained_room: &'static str,
}

impl RelaxedSpec {
    /// Returns the `G13` decline output key for `layer` (e.g., `"G13_m1"` or
    /// `"G13_space_m2"`).
    pub fn output_key(&self, layer: &str) -> String {
        format!("{}{layer}", self.decline_prefix)
    }
}

const WIDTH_SPEC: RelaxedSpec = RelaxedSpec {
    kind: RelaxedKind::RELAXED_WIDTH,
    table_key: "g13",
    decline_prefix: "G13_",
    statement: "no_widening",
    judge_prose: "line(s) with room for the relaxed figure",
    title: "Relaxed metal line width",
    least: "the least width",
    one: "line",
    many: "lines",
    left: "with room left at the least width",
    unexplained_room: "with room",
};

const END_CAP_SPEC: RelaxedSpec = RelaxedSpec {
    kind: RelaxedKind::RELAXED_END_CAP,
    table_key: "g13_end_cap",
    decline_prefix: "G13_end_cap_",
    statement: "least_end_caps",
    judge_prose: "gate end cap(s) with room for the relaxed figure",
    title: "Relaxed gate end cap",
    least: "the least end cap past the diffusion",
    one: "end cap",
    many: "end caps",
    left: "with room left at the least",
    unexplained_room: "with room",
};

const ENCLOSURE_SPEC: RelaxedSpec = RelaxedSpec {
    kind: RelaxedKind::RELAXED_ENCLOSURE,
    table_key: "g13_enclosure",
    decline_prefix: "G13_enclosure_",
    statement: "least_enclosures",
    judge_prose: "cut enclosure(s) with room for the relaxed figure",
    title: "Relaxed cut enclosure",
    least: "the least metal enclosure of a cut, at its sides and its ends,",
    one: "cut",
    many: "cuts",
    left: "with room left at the least enclosure",
    unexplained_room: "with room",
};

const SPACE_SPEC: RelaxedSpec = RelaxedSpec {
    kind: RelaxedKind::RELAXED_SPACE,
    table_key: "g13_space",
    decline_prefix: "G13_space_",
    statement: "allow_min_space",
    judge_prose: "pair(s) of nets' metal nearer than the relaxed space",
    title: "Relaxed metal space",
    least: "the least space between two nets' metal",
    one: "pair",
    many: "pairs",
    left: "nearer than the relaxed space",
    unexplained_room: "nearer than the relaxed space",
};

/// All relaxed-geometry finding kinds in canonical judge and table display order.
pub const RELAXED_SPECS: [RelaxedSpec; 4] = [WIDTH_SPEC, END_CAP_SPEC, ENCLOSURE_SPEC, SPACE_SPEC];

/// Returns the [`RelaxedSpec`] for a known [`RelaxedKind`], or `None` for
/// `RELAXED_KIND_UNSPECIFIED`.
///
/// Uses an exhaustive `match` with no wildcard arm so every new `RelaxedKind`
/// variant must be wired here (and the unit test over `RelaxedKind::values()`
/// rejects any non-unspecified variant returning `None`).
pub fn relaxed_spec(kind: RelaxedKind) -> Option<&'static RelaxedSpec> {
    match kind {
        RelaxedKind::RELAXED_WIDTH => Some(&WIDTH_SPEC),
        RelaxedKind::RELAXED_END_CAP => Some(&END_CAP_SPEC),
        RelaxedKind::RELAXED_ENCLOSURE => Some(&ENCLOSURE_SPEC),
        RelaxedKind::RELAXED_SPACE => Some(&SPACE_SPEC),
        RelaxedKind::RELAXED_KIND_UNSPECIFIED => None,
    }
}

/// Returns the [`RelaxedSpec`] for a wire finding kind, or `None` for
/// `RELAXED_KIND_UNSPECIFIED` or unrecognized wire enum values.
///
/// Single entry point used by the judge's invalid-kind check, unaccepted
/// finding collection, and `inherit_g13` so an unregistered or unrecognized
/// kind can never slip through silently.
pub fn relaxed_spec_of(kind: EnumValue<RelaxedKind>) -> Option<&'static RelaxedSpec> {
    kind.as_known().and_then(relaxed_spec)
}

/// Looks up a [`RelaxedSpec`] by its sign-off table line key (`"g13"`,
/// `"g13_end_cap"`, `"g13_enclosure"`, or `"g13_space"`).
pub fn relaxed_spec_by_key(key: &str) -> Option<&'static RelaxedSpec> {
    RELAXED_SPECS.iter().find(|spec| spec.table_key == key)
}

/// Which native-row relaxed figure a `Family::ROWS` table line reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowsKind {
    /// Poly-to-diffusion and poly-to-tap spacing (`layers = ["poly"]`).
    PolyToDiffusion,
    /// Wider-gate step end extension (`layers = ["diff"]`).
    StepGateEnd,
}

/// Metadata for one native-row relaxed figure (`Family::ROWS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowsSpec {
    /// Typed identifier for this row-relaxation figure.
    pub kind: RowsKind,
    /// Layer named in `allow_min_space(layers = [...])` for this figure.
    pub layer: &'static str,
    /// Built-in sign-off table line key (must be reserved in
    /// `ledare/pdk_checks.bzl`'s `RESERVED_CHECK_KEYS`).
    pub table_key: &'static str,
    /// Layout relaxation statement name that accepts this row figure.
    pub statement: &'static str,
    /// Sign-off table line title.
    pub title: &'static str,
    /// What minimum figure the relaxed threshold raises.
    pub least: &'static str,
}

/// All native-row relaxed figures in canonical table display order.
pub const ROWS_SPECS: [RowsSpec; 2] = [
    RowsSpec {
        kind: RowsKind::PolyToDiffusion,
        layer: "poly",
        table_key: "rows_poly",
        statement: "allow_min_space",
        title: "Relaxed poly-to-diffusion space",
        least: "the least space from poly to diffusion and to taps",
    },
    RowsSpec {
        kind: RowsKind::StepGateEnd,
        layer: "diff",
        table_key: "rows_diff",
        statement: "allow_min_space",
        title: "Relaxed step gate end",
        least: "the least end of the wider gate where a row steps between widths",
    },
];

/// Looks up a [`RowsSpec`] by its `allow_min_space` layer name (`"poly"` or `"diff"`).
pub fn rows_spec_by_layer(layer: &str) -> Option<&'static RowsSpec> {
    ROWS_SPECS.iter().find(|spec| spec.layer == layer)
}

/// Looks up a [`RowsSpec`] by its sign-off table line key (`"rows_poly"` or `"rows_diff"`).
pub fn rows_spec_by_key(key: &str) -> Option<&'static RowsSpec> {
    ROWS_SPECS.iter().find(|spec| spec.table_key == key)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use buffa::Enumeration;

    use super::*;

    #[test]
    fn every_relaxed_kind_and_rows_spec_round_trips_and_has_unique_keys() {
        // Every non-unspecified RelaxedKind variant must have a registered spec
        // in RELAXED_SPECS, and RELAXED_KIND_UNSPECIFIED must return None.
        let mut covered = BTreeSet::new();
        for &kind in RelaxedKind::values() {
            let spec = relaxed_spec(kind);
            assert_eq!(
                spec.is_some(),
                kind != RelaxedKind::RELAXED_KIND_UNSPECIFIED,
                "RelaxedKind::{kind:?} registration mismatch"
            );
            assert_eq!(relaxed_spec_of(kind.into()), spec);
            if let Some(spec) = spec {
                assert_eq!(spec.kind, kind);
                assert!(
                    RELAXED_SPECS.contains(spec),
                    "RelaxedKind::{kind:?} missing from RELAXED_SPECS"
                );
                covered.insert(spec.table_key);
            }
        }
        assert_eq!(covered.len(), RELAXED_SPECS.len());
        assert_eq!(relaxed_spec_of(EnumValue::Unknown(99)), None);

        let mut keys = BTreeSet::new();
        let mut prefixes = BTreeSet::new();
        let mut statements = BTreeSet::new();
        for spec in &RELAXED_SPECS {
            assert_eq!(relaxed_spec(spec.kind), Some(spec));
            assert_eq!(relaxed_spec_by_key(spec.table_key), Some(spec));
            assert!(
                keys.insert(spec.table_key),
                "duplicate key {}",
                spec.table_key
            );
            assert!(
                prefixes.insert(spec.decline_prefix),
                "duplicate prefix {}",
                spec.decline_prefix
            );
            assert!(
                statements.insert(spec.statement),
                "duplicate statement {}",
                spec.statement
            );
        }
        assert_eq!(relaxed_spec_by_key("unknown"), None);

        let mut layers = BTreeSet::new();
        for spec in &ROWS_SPECS {
            assert_eq!(rows_spec_by_layer(spec.layer), Some(spec));
            assert_eq!(rows_spec_by_key(spec.table_key), Some(spec));
            assert!(
                keys.insert(spec.table_key),
                "duplicate key {}",
                spec.table_key
            );
            assert!(layers.insert(spec.layer), "duplicate layer {}", spec.layer);
        }
        assert_eq!(rows_spec_by_layer("m1"), None);
        assert_eq!(rows_spec_by_key("rows_m1"), None);
    }

    #[test]
    fn every_relaxed_and_rows_table_key_is_reserved_in_pdk_checks_bzl() {
        let raw = std::env::var("RESERVED_CHECK_KEYS")
            .expect("RESERVED_CHECK_KEYS env var from ledare/pdk_checks.bzl");
        let reserved: BTreeSet<&str> = raw.split(',').filter(|s| !s.is_empty()).collect();
        for spec in &RELAXED_SPECS {
            assert!(
                reserved.contains(spec.table_key),
                "RelaxedSpec table_key {:?} is not in ledare/pdk_checks.bzl RESERVED_CHECK_KEYS",
                spec.table_key
            );
        }
        for spec in &ROWS_SPECS {
            assert!(
                reserved.contains(spec.table_key),
                "RowsSpec table_key {:?} is not in ledare/pdk_checks.bzl RESERVED_CHECK_KEYS",
                spec.table_key
            );
        }
    }
}
