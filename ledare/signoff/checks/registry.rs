// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Intrinsic metadata for Ledare's invariant and built-in sign-off checks.

/// One of Ledare's own invariant checks, which no PDK's `PdkList` declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvariantCheck {
    pub key: &'static str,
    pub figure: bool,
    pub layout: bool,
    pub opt_out: bool,
    pub spec: bool,
    pub unfinished: bool,
}

/// Ledare's own invariant checks, sorted by key.
pub const INVARIANT_CHECKS: [InvariantCheck; 4] = [
    InvariantCheck {
        key: "drops",
        figure: false,
        layout: true,
        opt_out: true,
        spec: false,
        unfinished: false,
    },
    InvariantCheck {
        key: "matching",
        figure: false,
        layout: true,
        opt_out: false,
        spec: false,
        unfinished: false,
    },
    InvariantCheck {
        key: "postlayout",
        figure: false,
        layout: true,
        opt_out: false,
        spec: true,
        unfinished: true,
    },
    InvariantCheck {
        key: "symmetry",
        figure: false,
        layout: true,
        opt_out: false,
        spec: false,
        unfinished: false,
    },
];

/// Keys of Ledare's own invariant checks, sorted.
pub const INVARIANT_CHECK_KEYS: [&str; 4] = ["drops", "matching", "postlayout", "symmetry"];

/// Keys of Ledare's own invariant checks whose listed shortfall marks a block
/// unfinished on every PDK.
pub const INVARIANT_UNFINISHING: [&str; 1] = ["postlayout"];

/// How a counted check pins its exact count in `exceptions.txtpb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountedKind {
    /// A `SignoffFinding`'s value is an exact count whose bound is formatted in
    /// prose (e.g. `u_shaped_diffusion`: `"2 Us"`).
    Finding,
    /// A `StatedSingleCuts` statement pins an exact count (`redundant_cuts`).
    StatedCuts,
}

/// Singular and plural nouns for a check whose `at_most` pins an exact count
/// rather than a ratio to a PDK figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountedNoun {
    pub kind: CountedKind,
    pub singular: &'static str,
    pub plural: &'static str,
}

/// Intrinsic traits of one Ledare invariant or built-in toolbox check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltinCheck {
    pub key: &'static str,
    /// Exact-count bound metadata, if this check pins a count rather than a
    /// ratio or unread bound.
    pub counted: Option<CountedNoun>,
    /// Whether this check's findings depend on fill polygons (Rule 2 of
    /// sign-off inheritance: a placement whose fill the parent pruned keeps
    /// its baseline only for checks that read no fill).
    pub reads_fill: bool,
}

const fn check(key: &'static str, reads_fill: bool) -> BuiltinCheck {
    BuiltinCheck {
        key,
        counted: None,
        reads_fill,
    }
}

/// Every Ledare invariant and built-in toolbox check, sorted by key.
///
/// Unknown/custom PDK-declared checks are intentionally supported outside this
/// table: [`builtin`] returns `None`, [`counted`] returns `None`, and
/// [`check_reads_fill`] fails closed (`true`).
pub const BUILTIN_CHECKS: &[BuiltinCheck] = &[
    check("antenna", true),
    check("butted_taps", true),
    check("contact_coverage", false),
    check("device_sizes", true),
    check("diode_bias", true),
    check("drc", true),
    check("drops", true),
    check("electromigration", true),
    check("guard_rings", true),
    check("high_voltage_wells", true),
    check("hot_carriers", true),
    check("matched_cuts", false),
    check("matching", true),
    check("mos_capacitor_area", false),
    check("narrow_poly", true),
    check("poly_currents", true),
    check("postlayout", true),
    check("preferred_resistor_currents", true),
    BuiltinCheck {
        key: "redundant_cuts",
        counted: Some(CountedNoun {
            kind: CountedKind::StatedCuts,
            singular: "stated single cut",
            plural: "stated single cuts",
        }),
        reads_fill: false,
    },
    check("resistor_currents", true),
    check("routing_over_resistors", false),
    check("source_tap_distance", true),
    check("speed_critical_fanout", false),
    check("symmetry", true),
    check("tap_contacts", false),
    check("tap_distance", true),
    BuiltinCheck {
        key: "u_shaped_diffusion",
        counted: Some(CountedNoun {
            kind: CountedKind::Finding,
            singular: "U",
            plural: "Us",
        }),
        reads_fill: true,
    },
    check("voltages", true),
    check("well_bias", false),
];

/// Looks up a built-in check by key.
pub fn builtin(key: &str) -> Option<&'static BuiltinCheck> {
    BUILTIN_CHECKS
        .binary_search_by_key(&key, |entry| entry.key)
        .ok()
        .map(|idx| &BUILTIN_CHECKS[idx])
}

/// Returns the counted-bound noun metadata for `key`, if it pins an exact
/// count (both finding-counted and stated-cuts-counted checks).
pub fn counted(key: &str) -> Option<CountedNoun> {
    builtin(key).and_then(|entry| entry.counted)
}

/// Returns the counted-bound noun metadata for `key` if its findings carry an
/// exact count formatted in prose (`CountedKind::Finding`).
pub fn finding_counted(key: &str) -> Option<CountedNoun> {
    counted(key).filter(|c| c.kind == CountedKind::Finding)
}

/// Iterates over the singular nouns of all finding-counted checks.
pub fn finding_counted_nouns() -> impl Iterator<Item = &'static str> {
    BUILTIN_CHECKS
        .iter()
        .filter_map(|entry| entry.counted)
        .filter(|c| c.kind == CountedKind::Finding)
        .map(|c| c.singular)
}

/// Returns whether `key` reads fill polygons for sign-off inheritance.
/// Fails closed (`true`) for any check not known to ignore fill.
pub fn check_reads_fill(key: &str) -> bool {
    builtin(key).is_none_or(|entry| entry.reads_fill)
}
