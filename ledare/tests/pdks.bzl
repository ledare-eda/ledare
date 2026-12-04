# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only PDK table and helpers for Ledare's own fixtures and tests."""

load("//ledare:listing.bzl", "ESTIMATES", "ESTIMATE_READERS")
load("//ledare:pdk.bzl", "PdkInfo", "PdkSetInfo")

visibility([
    "//framework_tests/...",
    "//ledare/...",
])

PDKS = {
    "gf180mcuD": "//pdks/gf180mcuD",
    "sky130A": "//pdks/sky130A",
}

REPOSITORIES = {
    "gf180mcuD": "gf180mcu",
    "sky130A": "sky130",
}

PDK_ESTIMATES = {
    "gf180mcuD": [
        "estimated_contact_coverage",
        "estimated_diffusion_stress",
        "estimated_forward_bias",
        "estimated_hot_carriers",
        "estimated_hot_carriers_current",
        "estimated_mos_capacitor_area",
        "estimated_narrow_poly",
        "estimated_narrow_poly_drop",
        "estimated_poly_resistor_voltage",
        "estimated_resistor_mismatch",
    ],
    "sky130A": [
        "estimated_electromigration_at_125c",
        "estimated_gate_body_voltage",
        "estimated_hot_carriers",
        "estimated_hot_carriers_current",
        "estimated_licon_electromigration",
        "estimated_matched_sizes",
        "estimated_mos_capacitor_area",
        "estimated_narrow_poly",
        "estimated_narrow_poly_drop",
        "estimated_poly_currents",
        "estimated_speed_critical_fanout",
        "estimated_tap_contacts",
        "estimated_well_bias",
    ],
}

def test_estimates_of(pdk, fills):
    """The names of the test PDK `pdk`'s estimates that fill `fills`, in order."""
    return sorted([
        name
        for name in PDK_ESTIMATES[pdk]
        if ESTIMATES[name].fills == fills
    ])

def test_estimates_read_by(pdk, reader):
    """The names of the test PDK `pdk`'s sign-off estimates read by `reader`."""
    return sorted([
        name
        for name in PDK_ESTIMATES[pdk]
        if ESTIMATES[name].fills == "signoff" and ESTIMATES[name].answers in ESTIMATE_READERS[reader]
    ])

def test_estimates_planned(pdk):
    """The names of the test PDK `pdk`'s estimates that the pool's planning reads."""
    return sorted([
        name
        for name in PDK_ESTIMATES[pdk]
        if ESTIMATES[name].plans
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
        for check in info.guideline_checks:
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
    doc = "Writes `PdkInfo.guideline_checks` and `PdkInfo.guideline_matching_rules` for test fixtures.",
)
