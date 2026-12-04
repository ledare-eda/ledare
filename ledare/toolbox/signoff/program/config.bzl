# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The sign-off tool's configuration, filled from the PDK package's estimates.

`signoff_tool_config` fills a PDK's own `SignoffToolConfig`
(ledare/pdk/signoff_tool.proto, `pdks/<pdk>/<pdk>_signoff_tool.txtpb`) with
the PDK package's estimates of its hazards' figures, as answers.py filled the
catalogue's `signoff` set, into the file that the sign-off program reads, the
tool's `config` (proposals/pdk_packages.md, "Step 2's toolbox split", 2.17)."""

load("//ledare:pdk_checks.bzl", "PdkEstimateInfo")
load("//ledare/pdk:answers.bzl", "ANSWERS_TOOL_ATTR", "signoff_tool_answers_action")

visibility(["//ledare/toolbox/signoff"])

# The catalogue's hazards that the sign-off program checks
# (`SignoffToolConfig`'s, in the catalogue's order), whose estimates fill its
# configuration.
SIGNOFF_TOOL_HAZARDS = (
    "tap_distance",
    "well_bias",
    "tap_contacts",
    "contact_coverage",
    "redundant_cuts",
    "matched_cuts",
    "device_sizes",
    "mos_capacitor_area",
    "speed_critical_fanout",
    "butted_taps",
    "guard_rings",
    "routing_over_resistors",
    "u_shaped_diffusion",
    "source_tap_distance",
)

def _signoff_tool_config_impl(ctx):
    estimates = sorted(
        [
            est
            for est in [target[PdkEstimateInfo] for target in ctx.attr.estimates]
            if est.fills == "signoff" and est.answers in SIGNOFF_TOOL_HAZARDS
        ],
        key = lambda est: est.name,
    )
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    signoff_tool_answers_action(
        ctx,
        out,
        descriptor = ctx.file.descriptor,
        config = ctx.file.config,
        estimates = [est.file for est in estimates],
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

signoff_tool_config = rule(
    implementation = _signoff_tool_config_impl,
    doc = """Fills a PDK's sign-off tool's configuration from its estimates.

Writes `<name>.binpb`, the PDK's own `SignoffToolConfig` (`config`) with each
figure of its hazards that it leaves out filled from those of `estimates`
that fill one of them (`SIGNOFF_TOOL_HAZARDS`), in their names' order, and the
fill's records (answers.py's `--signoff-tool`).""",
    attrs = dict(
        {
            "config": attr.label(
                allow_single_file = [".binpb"],
                mandatory = True,
                doc = "The PDK's compiled `SignoffToolConfig`, its own file.",
            ),
            "descriptor": attr.label(
                allow_single_file = [".binpb"],
                mandatory = True,
                doc = "The PDK's compiled descriptor, which names the PDK whose estimates fill it.",
            ),
            "estimates": attr.label_list(
                providers = [PdkEstimateInfo],
                doc = "The PDK package's `ledare_estimate` targets.",
            ),
        },
        **ANSWERS_TOOL_ATTR
    ),
)
