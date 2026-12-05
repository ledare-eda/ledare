# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only PDK table and helpers for Ledare's own fixtures and tests."""

load("//ledare:pdk.bzl", "PdkInfo", "PdkSetInfo")

visibility([
    "//framework_tests/...",
    "//ledare/...",
])

# Explicit target labels for every PDK used by Ledare's own tests and fixtures.
# Tests look targets up here (or via `pdk_target`, `pdk_answers_target`,
# `pdk_estimate`) instead of formatting `//pdks/<pdk>:<pdk>_...` strings.
PDK_TARGETS = {
    "gf180mcuD": struct(
        answers = {
            "matching": "//pdks/gf180mcuD:gf180mcuD_matching_answers",
            "poly_currents": "//pdks/gf180mcuD:gf180mcuD_poly_currents_answers",
            "pool": "//pdks/gf180mcuD:gf180mcuD_pool_answers",
            "signoff": "//pdks/gf180mcuD:gf180mcuD_signoff_answers",
            "table": "//pdks/gf180mcuD:gf180mcuD_table_answers",
        },
        cell_devices_binpb = "//pdks/gf180mcuD:gf180mcuD_cell_devices_binpb",
        descriptor = "//pdks/gf180mcuD:descriptor",
        descriptor_binpb = "//pdks/gf180mcuD:gf180mcuD_descriptor_binpb",
        descriptor_lib = "//pdks/gf180mcuD:gf180mcuD_descriptor",
        diode_bias_config = "//pdks/gf180mcuD:gf180mcuD_diode_bias_binpb",
        electromigration_config = "//pdks/gf180mcuD:gf180mcuD_electromigration_config",
        estimate_targets = {
            "estimated_contact_coverage": "//pdks/gf180mcuD:estimated_contact_coverage",
            "estimated_diffusion_stress": "//pdks/gf180mcuD:estimated_diffusion_stress",
            "estimated_forward_bias": "//pdks/gf180mcuD:estimated_forward_bias",
            "estimated_hot_carriers": "//pdks/gf180mcuD:estimated_hot_carriers",
            "estimated_hot_carriers_current": "//pdks/gf180mcuD:estimated_hot_carriers_current",
            "estimated_mos_capacitor_area": "//pdks/gf180mcuD:estimated_mos_capacitor_area",
            "estimated_narrow_poly": "//pdks/gf180mcuD:estimated_narrow_poly",
            "estimated_narrow_poly_drop": "//pdks/gf180mcuD:estimated_narrow_poly_drop",
            "estimated_poly_resistor_voltage": "//pdks/gf180mcuD:estimated_poly_resistor_voltage",
            "estimated_resistor_mismatch": "//pdks/gf180mcuD:estimated_resistor_mismatch",
        },
        estimates = {
            "estimated_contact_coverage": "//pdks/gf180mcuD:gf180mcuD_estimated_contact_coverage",
            "estimated_diffusion_stress": "//pdks/gf180mcuD:gf180mcuD_estimated_diffusion_stress",
            "estimated_forward_bias": "//pdks/gf180mcuD:gf180mcuD_estimated_forward_bias",
            "estimated_hot_carriers": "//pdks/gf180mcuD:gf180mcuD_estimated_hot_carriers",
            "estimated_hot_carriers_current": "//pdks/gf180mcuD:gf180mcuD_estimated_hot_carriers_current",
            "estimated_mos_capacitor_area": "//pdks/gf180mcuD:gf180mcuD_estimated_mos_capacitor_area",
            "estimated_narrow_poly": "//pdks/gf180mcuD:gf180mcuD_estimated_narrow_poly",
            "estimated_narrow_poly_drop": "//pdks/gf180mcuD:gf180mcuD_estimated_narrow_poly_drop",
            "estimated_poly_resistor_voltage": "//pdks/gf180mcuD:gf180mcuD_estimated_poly_resistor_voltage",
            "estimated_resistor_mismatch": "//pdks/gf180mcuD:gf180mcuD_estimated_resistor_mismatch",
        },
        estimates_all_binpb = "//pdks/gf180mcuD:gf180mcuD_estimates_all_binpb",
        estimates_binpb = "//pdks/gf180mcuD:gf180mcuD_estimates_binpb",
        estimates_read_binpb = {
            "estimated_contact_coverage": "//pdks/gf180mcuD:gf180mcuD_estimated_contact_coverage_read_binpb",
            "estimated_diffusion_stress": "//pdks/gf180mcuD:gf180mcuD_estimated_diffusion_stress_read_binpb",
            "estimated_forward_bias": "//pdks/gf180mcuD:gf180mcuD_estimated_forward_bias_read_binpb",
            "estimated_hot_carriers": "//pdks/gf180mcuD:gf180mcuD_estimated_hot_carriers_read_binpb",
            "estimated_hot_carriers_current": "//pdks/gf180mcuD:gf180mcuD_estimated_hot_carriers_current_read_binpb",
            "estimated_mos_capacitor_area": "//pdks/gf180mcuD:gf180mcuD_estimated_mos_capacitor_area_read_binpb",
            "estimated_narrow_poly": "//pdks/gf180mcuD:gf180mcuD_estimated_narrow_poly_read_binpb",
            "estimated_narrow_poly_drop": "//pdks/gf180mcuD:gf180mcuD_estimated_narrow_poly_drop_read_binpb",
            "estimated_poly_resistor_voltage": "//pdks/gf180mcuD:gf180mcuD_estimated_poly_resistor_voltage_read_binpb",
            "estimated_resistor_mismatch": "//pdks/gf180mcuD:gf180mcuD_estimated_resistor_mismatch_read_binpb",
        },
        estimates_whole = {
            "estimated_contact_coverage": "//pdks/gf180mcuD:gf180mcuD_estimated_contact_coverage_whole",
            "estimated_diffusion_stress": "//pdks/gf180mcuD:gf180mcuD_estimated_diffusion_stress_whole",
            "estimated_forward_bias": "//pdks/gf180mcuD:gf180mcuD_estimated_forward_bias_whole",
            "estimated_hot_carriers": "//pdks/gf180mcuD:gf180mcuD_estimated_hot_carriers_whole",
            "estimated_hot_carriers_current": "//pdks/gf180mcuD:gf180mcuD_estimated_hot_carriers_current_whole",
            "estimated_mos_capacitor_area": "//pdks/gf180mcuD:gf180mcuD_estimated_mos_capacitor_area_whole",
            "estimated_narrow_poly": "//pdks/gf180mcuD:gf180mcuD_estimated_narrow_poly_whole",
            "estimated_narrow_poly_drop": "//pdks/gf180mcuD:gf180mcuD_estimated_narrow_poly_drop_whole",
            "estimated_poly_resistor_voltage": "//pdks/gf180mcuD:gf180mcuD_estimated_poly_resistor_voltage_whole",
            "estimated_resistor_mismatch": "//pdks/gf180mcuD:gf180mcuD_estimated_resistor_mismatch_whole",
        },
        extraction = "//pdks/gf180mcuD:extraction",
        extraction_config = "//pdks/gf180mcuD:gf180mcuD_extraction_binpb",
        fill = "//pdks/gf180mcuD:fill",
        fill_config = "//pdks/gf180mcuD:gf180mcuD_fill_binpb",
        fill_files = "//pdks/gf180mcuD:gf180mcuD_fill_files",
        hot_carriers_config = "//pdks/gf180mcuD:gf180mcuD_hot_carriers_config",
        installed = "@gf180mcu//:gf180mcuD",
        klayout_layer_files = "//pdks/gf180mcuD:gf180mcuD_klayout_layer_files",
        klayout_lvs = "//pdks/gf180mcuD:gf180mcuD_klayout_lvs",
        library = "//pdks/gf180mcuD:gf180mcuD_library",
        list = "//pdks/gf180mcuD:list",
        lvs = "//pdks/gf180mcuD:lvs",
        lvs_config = "//pdks/gf180mcuD:gf180mcuD_lvs_binpb",
        magic_extraction = "@gf180mcu//:gf180mcuD_magic_extraction",
        manifest = "//pdks/gf180mcuD:manifest",
        mismatch_models = "//pdks/gf180mcuD:gf180mcuD_mismatch_models",
        model_bins = "//pdks/gf180mcuD:gf180mcuD_model_bins",
        model_bins_binpb = "//pdks/gf180mcuD:gf180mcuD_model_bins_binpb",
        model_sources = "//pdks/gf180mcuD:gf180mcuD_model_sources",
        models = "//pdks/gf180mcuD:gf180mcuD_models",
        narrow_poly_config = "//pdks/gf180mcuD:gf180mcuD_narrow_poly_config",
        pdk = "//pdks/gf180mcuD",
        physical_verification = "//pdks/gf180mcuD:gf180mcuD_physical_verification",
        poly_currents_config = "//pdks/gf180mcuD:gf180mcuD_poly_currents_config",
        resistor_currents_config = "//pdks/gf180mcuD:gf180mcuD_resistor_currents_config",
        rules_txtpb = "//pdks/gf180mcuD:gf180mcuD_rules.txtpb",
        runfiles_manifest = "//pdks/gf180mcuD:runfiles_manifest",
        signoff_binpb = "//pdks/gf180mcuD:gf180mcuD_signoff_binpb",
        signoff_lib = "//pdks/gf180mcuD:gf180mcuD_signoff",
        signoff_tool_config = "//pdks/gf180mcuD:signoff_tool_config",
        simulation_binpb = "//pdks/gf180mcuD:gf180mcuD_simulation_binpb",
        simulator = "//pdks/gf180mcuD:ngspice",
        simulator_facts = "//pdks/gf180mcuD:ngspice_facts",
        stress_coefficients = {
            "estimated_diffusion_stress": "//pdks/gf180mcuD:gf180mcuD_estimated_diffusion_stress_coefficients",
        },
        stress_coefficients_binpb = {
            "estimated_diffusion_stress": "//pdks/gf180mcuD:gf180mcuD_estimated_diffusion_stress_coefficients_binpb",
        },
        voltages_config = "//pdks/gf180mcuD:gf180mcuD_voltages_config",
    ),
    "sky130A": struct(
        answers = {
            "matching": "//pdks/sky130A:sky130A_matching_answers",
            "poly_currents": "//pdks/sky130A:sky130A_poly_currents_answers",
            "pool": "//pdks/sky130A:sky130A_pool_answers",
            "signoff": "//pdks/sky130A:sky130A_signoff_answers",
            "table": "//pdks/sky130A:sky130A_table_answers",
        },
        cell_devices_binpb = "//pdks/sky130A:sky130A_cell_devices_binpb",
        descriptor = "//pdks/sky130A:descriptor",
        descriptor_binpb = "//pdks/sky130A:sky130A_descriptor_binpb",
        descriptor_lib = "//pdks/sky130A:sky130A_descriptor",
        diode_bias_config = "//pdks/sky130A:sky130A_diode_bias_binpb",
        electromigration_config = "//pdks/sky130A:sky130A_electromigration_config",
        estimate_targets = {
            "estimated_electromigration_at_125c": "//pdks/sky130A:estimated_electromigration_at_125c",
            "estimated_gate_body_voltage": "//pdks/sky130A:estimated_gate_body_voltage",
            "estimated_hot_carriers": "//pdks/sky130A:estimated_hot_carriers",
            "estimated_hot_carriers_current": "//pdks/sky130A:estimated_hot_carriers_current",
            "estimated_licon_electromigration": "//pdks/sky130A:estimated_licon_electromigration",
            "estimated_matched_sizes": "//pdks/sky130A:estimated_matched_sizes",
            "estimated_mos_capacitor_area": "//pdks/sky130A:estimated_mos_capacitor_area",
            "estimated_narrow_poly": "//pdks/sky130A:estimated_narrow_poly",
            "estimated_narrow_poly_drop": "//pdks/sky130A:estimated_narrow_poly_drop",
            "estimated_poly_currents": "//pdks/sky130A:estimated_poly_currents",
            "estimated_speed_critical_fanout": "//pdks/sky130A:estimated_speed_critical_fanout",
            "estimated_tap_contacts": "//pdks/sky130A:estimated_tap_contacts",
            "estimated_well_bias": "//pdks/sky130A:estimated_well_bias",
        },
        estimates = {
            "estimated_electromigration_at_125c": "//pdks/sky130A:sky130A_estimated_electromigration_at_125c",
            "estimated_gate_body_voltage": "//pdks/sky130A:sky130A_estimated_gate_body_voltage",
            "estimated_hot_carriers": "//pdks/sky130A:sky130A_estimated_hot_carriers",
            "estimated_hot_carriers_current": "//pdks/sky130A:sky130A_estimated_hot_carriers_current",
            "estimated_licon_electromigration": "//pdks/sky130A:sky130A_estimated_licon_electromigration",
            "estimated_matched_sizes": "//pdks/sky130A:sky130A_estimated_matched_sizes",
            "estimated_mos_capacitor_area": "//pdks/sky130A:sky130A_estimated_mos_capacitor_area",
            "estimated_narrow_poly": "//pdks/sky130A:sky130A_estimated_narrow_poly",
            "estimated_narrow_poly_drop": "//pdks/sky130A:sky130A_estimated_narrow_poly_drop",
            "estimated_poly_currents": "//pdks/sky130A:sky130A_estimated_poly_currents",
            "estimated_speed_critical_fanout": "//pdks/sky130A:sky130A_estimated_speed_critical_fanout",
            "estimated_tap_contacts": "//pdks/sky130A:sky130A_estimated_tap_contacts",
            "estimated_well_bias": "//pdks/sky130A:sky130A_estimated_well_bias",
        },
        estimates_all_binpb = "//pdks/sky130A:sky130A_estimates_all_binpb",
        estimates_binpb = "//pdks/sky130A:sky130A_estimates_binpb",
        estimates_read_binpb = {
            "estimated_electromigration_at_125c": "//pdks/sky130A:sky130A_estimated_electromigration_at_125c_read_binpb",
            "estimated_gate_body_voltage": "//pdks/sky130A:sky130A_estimated_gate_body_voltage_read_binpb",
            "estimated_hot_carriers": "//pdks/sky130A:sky130A_estimated_hot_carriers_read_binpb",
            "estimated_hot_carriers_current": "//pdks/sky130A:sky130A_estimated_hot_carriers_current_read_binpb",
            "estimated_licon_electromigration": "//pdks/sky130A:sky130A_estimated_licon_electromigration_read_binpb",
            "estimated_matched_sizes": "//pdks/sky130A:sky130A_estimated_matched_sizes_read_binpb",
            "estimated_mos_capacitor_area": "//pdks/sky130A:sky130A_estimated_mos_capacitor_area_read_binpb",
            "estimated_narrow_poly": "//pdks/sky130A:sky130A_estimated_narrow_poly_read_binpb",
            "estimated_narrow_poly_drop": "//pdks/sky130A:sky130A_estimated_narrow_poly_drop_read_binpb",
            "estimated_poly_currents": "//pdks/sky130A:sky130A_estimated_poly_currents_read_binpb",
            "estimated_speed_critical_fanout": "//pdks/sky130A:sky130A_estimated_speed_critical_fanout_read_binpb",
            "estimated_tap_contacts": "//pdks/sky130A:sky130A_estimated_tap_contacts_read_binpb",
            "estimated_well_bias": "//pdks/sky130A:sky130A_estimated_well_bias_read_binpb",
        },
        estimates_whole = {
            "estimated_electromigration_at_125c": "//pdks/sky130A:sky130A_estimated_electromigration_at_125c_whole",
            "estimated_gate_body_voltage": "//pdks/sky130A:sky130A_estimated_gate_body_voltage_whole",
            "estimated_hot_carriers": "//pdks/sky130A:sky130A_estimated_hot_carriers_whole",
            "estimated_hot_carriers_current": "//pdks/sky130A:sky130A_estimated_hot_carriers_current_whole",
            "estimated_licon_electromigration": "//pdks/sky130A:sky130A_estimated_licon_electromigration_whole",
            "estimated_matched_sizes": "//pdks/sky130A:sky130A_estimated_matched_sizes_whole",
            "estimated_mos_capacitor_area": "//pdks/sky130A:sky130A_estimated_mos_capacitor_area_whole",
            "estimated_narrow_poly": "//pdks/sky130A:sky130A_estimated_narrow_poly_whole",
            "estimated_narrow_poly_drop": "//pdks/sky130A:sky130A_estimated_narrow_poly_drop_whole",
            "estimated_poly_currents": "//pdks/sky130A:sky130A_estimated_poly_currents_whole",
            "estimated_speed_critical_fanout": "//pdks/sky130A:sky130A_estimated_speed_critical_fanout_whole",
            "estimated_tap_contacts": "//pdks/sky130A:sky130A_estimated_tap_contacts_whole",
            "estimated_well_bias": "//pdks/sky130A:sky130A_estimated_well_bias_whole",
        },
        extraction = "//pdks/sky130A:extraction",
        extraction_config = "//pdks/sky130A:sky130A_extraction_binpb",
        fill = "//pdks/sky130A:fill",
        fill_config = "//pdks/sky130A:sky130A_fill_binpb",
        fill_files = "//pdks/sky130A:sky130A_fill_files",
        hot_carriers_config = "//pdks/sky130A:sky130A_hot_carriers_config",
        high_voltage_wells_config = "//pdks/sky130A:sky130A_high_voltage_wells_binpb",
        installed = "@sky130//:sky130A",
        klayout_layer_files = "//pdks/sky130A:sky130A_klayout_layer_files",
        klayout_lvs = "//pdks/sky130A:sky130A_klayout_lvs",
        library = "//pdks/sky130A:sky130A_library",
        list = "//pdks/sky130A:list",
        lvs = "//pdks/sky130A:lvs",
        lvs_config = "//pdks/sky130A:sky130A_lvs_binpb",
        magic_extraction = "@sky130//:sky130A_magic_extraction",
        manifest = "//pdks/sky130A:manifest",
        mismatch_models = "//pdks/sky130A:sky130A_mismatch_models",
        model_bins = "//pdks/sky130A:sky130A_model_bins",
        model_bins_binpb = "//pdks/sky130A:sky130A_model_bins_binpb",
        model_sources = "//pdks/sky130A:sky130A_model_sources",
        models = "//pdks/sky130A:sky130A_models",
        narrow_poly_config = "//pdks/sky130A:sky130A_narrow_poly_config",
        pdk = "//pdks/sky130A",
        physical_verification = "//pdks/sky130A:sky130A_physical_verification",
        poly_currents_config = "//pdks/sky130A:sky130A_poly_currents_config",
        preferred_resistor_currents_config = "//pdks/sky130A:sky130A_preferred_resistor_currents_config",
        resistor_currents_config = "//pdks/sky130A:sky130A_resistor_currents_config",
        rules_txtpb = "//pdks/sky130A:sky130A_rules.txtpb",
        runfiles_manifest = "//pdks/sky130A:runfiles_manifest",
        signoff_binpb = "//pdks/sky130A:sky130A_signoff_binpb",
        signoff_lib = "//pdks/sky130A:sky130A_signoff",
        signoff_tool_config = "//pdks/sky130A:signoff_tool_config",
        simulation_binpb = "//pdks/sky130A:sky130A_simulation_binpb",
        simulator = "//pdks/sky130A:ngspice",
        simulator_facts = "//pdks/sky130A:ngspice_facts",
        stress_coefficients = {},
        stress_coefficients_binpb = {},
        voltages_config = "//pdks/sky130A:sky130A_voltages_config",
    ),
}

PDKS = {pdk: targets.pdk for pdk, targets in PDK_TARGETS.items()}

PDK_ESTIMATES = {pdk: sorted(targets.estimates) for pdk, targets in PDK_TARGETS.items()}

def pdk_target(pdk, kind):
    """Returns the explicit target label of `kind` for test PDK `pdk`.

    Args:
      pdk: Test PDK short name (key in `PDK_TARGETS`).
      kind: Single-label field name on `PDK_TARGETS[pdk]`.

    Returns:
      The explicit Bazel label string.
    """
    if pdk not in PDK_TARGETS:
        fail("unknown test PDK %r (known: %s)" % (pdk, ", ".join(sorted(PDK_TARGETS))))
    targets = PDK_TARGETS[pdk]
    if not hasattr(targets, kind):
        fail("unknown PDK target kind %r for %r" % (kind, pdk))
    value = getattr(targets, kind)
    if type(value) != type(""):
        fail("PDK target %r for %r is not a single label; use a dedicated helper" % (kind, pdk))
    return value

def pdk_answers_target(pdk, answers):
    """Returns the explicit `pdk_answers` target label for test PDK `pdk`.

    Args:
      pdk: Test PDK short name (key in `PDK_TARGETS`).
      answers: Answers set key (key in `//ledare/pdk:answers.bzl`'s `ANSWERS`).

    Returns:
      The explicit Bazel label string.
    """
    if pdk not in PDK_TARGETS:
        fail("unknown test PDK %r (known: %s)" % (pdk, ", ".join(sorted(PDK_TARGETS))))
    table = PDK_TARGETS[pdk].answers
    if answers not in table:
        fail("unknown answers key %r for %r" % (answers, pdk))
    return table[answers]

def pdk_estimate(pdk, name, kind = "read"):
    """Returns the explicit estimate target label for test PDK `pdk`.

    Args:
      pdk: Test PDK short name (key in `PDK_TARGETS`).
      name: Estimate name (entry in `PDK_ESTIMATES[pdk]`).
      kind: Target variant: `"read"` (default), `"read_binpb"`, `"whole"`,
        `"coefficients"`, or `"coefficients_binpb"`.

    Returns:
      The explicit Bazel label string.
    """
    if pdk not in PDK_TARGETS:
        fail("unknown test PDK %r (known: %s)" % (pdk, ", ".join(sorted(PDK_TARGETS))))
    targets = PDK_TARGETS[pdk]
    if kind == "read":
        table = targets.estimates
    elif kind == "read_binpb":
        table = targets.estimates_read_binpb
    elif kind == "whole":
        table = targets.estimates_whole
    elif kind == "coefficients":
        table = targets.stress_coefficients
    elif kind == "coefficients_binpb":
        table = targets.stress_coefficients_binpb
    else:
        fail("unknown estimate target kind %r (expected 'read', 'read_binpb', 'whole', 'coefficients', or 'coefficients_binpb')" % kind)
    if name not in table:
        fail("unknown %s estimate %r for %r" % (kind, name, pdk))
    return table[name]

# Test-only metadata for the estimates in `PDK_TARGETS`, used at loading time
# to select data deps in test BUILD files without reintroducing a central
# framework listing. Each tuple is `(fills, answers, plans)`.
_TEST_ESTIMATE_META = {
    "estimated_contact_coverage": ("signoff", "contact_coverage", False),
    "estimated_diffusion_stress": ("stress", "", False),
    "estimated_electromigration_at_125c": ("signoff", "electromigration", True),
    "estimated_forward_bias": ("signoff", "voltages", False),
    "estimated_gate_body_voltage": ("signoff", "voltages", False),
    "estimated_hot_carriers": ("signoff", "hot_carriers", False),
    "estimated_hot_carriers_current": ("signoff", "hot_carriers", False),
    "estimated_licon_electromigration": ("signoff", "electromigration", False),
    "estimated_matched_sizes": ("signoff", "matching", False),
    "estimated_mos_capacitor_area": ("signoff", "mos_capacitor_area", False),
    "estimated_narrow_poly": ("signoff", "narrow_poly", False),
    "estimated_narrow_poly_drop": ("signoff", "narrow_poly", False),
    "estimated_poly_currents": ("signoff", "poly_currents", False),
    "estimated_poly_resistor_voltage": ("signoff", "voltages", False),
    "estimated_resistor_mismatch": ("mismatch", "", False),
    "estimated_speed_critical_fanout": ("signoff", "speed_critical_fanout", False),
    "estimated_tap_contacts": ("signoff", "tap_contacts", False),
    "estimated_well_bias": ("signoff", "well_bias", False),
}

_TEST_READER_ANSWERS = {
    "diode_bias": ("voltages",),
    "electromigration": ("electromigration",),
    "hot_carriers": ("hot_carriers",),
    "matching": ("matching",),
    "narrow_poly": ("narrow_poly",),
    "poly_currents": ("poly_currents",),
    "signoff": (
        "contact_coverage",
        "mos_capacitor_area",
        "redundant_cuts",
        "speed_critical_fanout",
        "tap_contacts",
        "well_bias",
    ),
    "voltages": ("voltages",),
}

def test_estimates_of(pdk, fills):
    """The names of the test PDK `pdk`'s estimates that fill `fills`, in order."""
    return sorted([
        name
        for name in PDK_ESTIMATES[pdk]
        if _TEST_ESTIMATE_META[name][0] == fills
    ])

def test_estimates_read_by(pdk, reader):
    """The names of the test PDK `pdk`'s sign-off estimates read by `reader`."""
    answers = _TEST_READER_ANSWERS[reader]
    return sorted([
        name
        for name in PDK_ESTIMATES[pdk]
        if _TEST_ESTIMATE_META[name][0] == "signoff" and _TEST_ESTIMATE_META[name][1] in answers
    ])

def test_estimates_planned(pdk):
    """The names of the test PDK `pdk`'s estimates that the pool's planning reads."""
    return sorted([
        name
        for name in PDK_ESTIMATES[pdk]
        if _TEST_ESTIMATE_META[name][2]
    ])

def _pdk_set_impl(ctx):
    return [PdkSetInfo(
        pdks = {name: target[PdkInfo] for name, target in ctx.attr.pdks.items()},
    )]

pdk_set = rule(
    implementation = _pdk_set_impl,
    attrs = {
        "pdks": attr.string_keyed_label_dict(mandatory = True, providers = [PdkInfo]),
    },
    doc = "Test-only `PdkSetInfo` provider wrapping a dict of `ledare_pdk` targets.",
)

def _pdk_guidelines_file_impl(ctx):
    lines = []
    for target in sorted(ctx.attr.pdks, key = lambda t: t[PdkInfo].name):
        info = target[PdkInfo]
        lines.append("pdk|%s" % info.name)
        for check in sorted([c.key for c in info.checks if c.kind == "tool" and c.basis == "guideline"]):
            lines.append("check|%s|%s" % (info.name, check))
        for rule_name in info.guideline_matching_rules:
            lines.append("matching|%s|%s" % (info.name, rule_name))
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(out, "\n".join(lines) + "\n")
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

pdk_guidelines_file = rule(
    implementation = _pdk_guidelines_file_impl,
    attrs = {
        "pdks": attr.label_list(mandatory = True, providers = [PdkInfo]),
    },
    doc = "Writes implemented guideline checks from `PdkInfo.checks` and `PdkInfo.guideline_matching_rules` for test fixtures.",
)
