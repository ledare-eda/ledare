# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The parity of external SPICE's grammar in Rust with external_spice.py's
(proposals/done/layout_in_rust.md, step 11b): on each extraction, its extracted
netlist and mutations of it parsed by both, with and without the names that
Magic makes up, and its values read by both, with its PDK's vocabulary
(ledare/circuit/external_spice_parity.py), which fails on a difference.
Applied from the command line to extractions:

    bazel build \\
        --aspects=//ledare/layout:external_spice_parity.bzl%external_spice_parity \\
        --output_groups=external_spice_parity <extractions>
"""

load("//ledare/layout:layout.bzl", "LedareExtractionInfo")

def _external_spice_parity_impl(target, ctx):
    if LedareExtractionInfo not in target:
        return []
    info = target[LedareExtractionInfo]
    pdk_info = info.layout.pdk_info
    same = ctx.actions.declare_file(
        info.extracted.basename.removesuffix(".spice") + "_external_spice_parity.txt",
    )
    ctx.actions.run(
        executable = ctx.attr._parity[DefaultInfo].files_to_run,
        arguments = [
            "--extracted=" + info.extracted.path,
            "--pdk-manifest=" + pdk_info.manifest.path,
            "--out=" + same.path,
        ],
        # The manifest names the descriptor and the PDK's
        # `ledare.Simulation`, the one that its extraction tool takes, which
        # the vocabulary reads too.
        inputs = [
            info.extracted,
            pdk_info.manifest,
            pdk_info.descriptor,
            pdk_info.extraction.simulation,
        ],
        outputs = [same],
        mnemonic = "LedareExternalSpiceParity",
        progress_message = "Parsing the extracted netlist of %{label} by both grammars",
    )
    return [OutputGroupInfo(external_spice_parity = depset([same]))]

external_spice_parity = aspect(
    implementation = _external_spice_parity_impl,
    attrs = {
        "_parity": attr.label(
            default = "//ledare/circuit:external_spice_parity_program",
            executable = True,
            cfg = "exec",
        ),
    },
)
