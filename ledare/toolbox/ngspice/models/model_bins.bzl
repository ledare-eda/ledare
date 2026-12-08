# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The bins of a PDK's MOSFET cells' models, which a build step extracts from
Ledare's copy of the PDK's models (see model_bins_extraction.py)."""

load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)

def _pdk_model_bins_impl(ctx):
    ctx.actions.run(
        executable = ctx.executable._tool,
        arguments = [
            "--descriptor=" + ctx.file.descriptor.path,
            "--simulation=" + ctx.file.simulation.path,
            "--spice-card-format=" + ctx.file.spice_card_format.path,
            "--models=" + ctx.file.models.path,
            "--output=" + ctx.outputs.out.path,
        ],
        inputs = [ctx.file.descriptor, ctx.file.simulation, ctx.file.spice_card_format, ctx.file.models],
        outputs = [ctx.outputs.out],
        mnemonic = "LedareModelBins",
        progress_message = "Extracting the model bins of %{label}",
    )
    return [DefaultInfo(
        files = depset([ctx.outputs.out]),
        runfiles = ctx.runfiles(files = [ctx.outputs.out]),
    )]

# The bins of the models of each MOSFET cell of `descriptor`, a compiled
# descriptor, from `models`, Ledare's copy of the PDK's models
# (`pdk_models`, models.bzl), a directory laid out as the PDK's root, which
# the simulations include, as `simulation`, the simulator's compiled
# configuration, loads them, in the netlists' unit and form of
# `spice_card_format`, the PDK's cards' facts: `out`, a binary ModelBins
# (model_bins.proto).
pdk_model_bins = rule(
    implementation = _pdk_model_bins_impl,
    attrs = {
        "descriptor": attr.label(allow_single_file = True, mandatory = True),
        "models": attr.label(allow_single_file = True, mandatory = True),
        "out": attr.output(mandatory = True),
        "simulation": attr.label(allow_single_file = True, mandatory = True),
        "spice_card_format": attr.label(allow_single_file = [".binpb"], mandatory = True),
        "_tool": attr.label(
            default = "//ledare/toolbox/ngspice/models:model_bins_tool",
            executable = True,
            cfg = "exec",
        ),
    },
)
