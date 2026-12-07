# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's copies of a PDK's models, which its simulations include (see
models.py): each section of the PDK's libraries in a file of its own, with
Ledare's estimate of each finger's stress where the models leave it out,
and, for Monte Carlo samples, the cells that vary taking their mismatch
from each instance."""

load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)

def _pdk_models_impl(ctx):
    output = ctx.actions.declare_directory(ctx.label.name)
    root = ctx.file.root.dirname
    ctx.actions.run(
        executable = ctx.executable._tool,
        arguments = [
            "--descriptor=" + ctx.file.descriptor.path,
            "--simulation=" + ctx.file.simulation.path,
            "--spice-card-format=" + ctx.file.spice_card_format.path,
            "--root=" + root,
            "--variant=" + ctx.attr.variant,
            "--output=" + output.path,
        ] + ["--stress=" + stress.path for stress in ctx.files.stress] + (["--mismatch"] if ctx.attr.mismatch else []) + [
            "--estimate=" + estimate.path
            for estimate in ctx.files.estimates
        ],
        inputs = depset([ctx.file.descriptor, ctx.file.simulation, ctx.file.spice_card_format, ctx.file.root] + ctx.files.estimates + ctx.files.stress, transitive = [ctx.attr.models[DefaultInfo].files]),
        outputs = [output],
        mnemonic = "LedareModels",
        progress_message = "Copying the models of %{label}",
    )
    return [DefaultInfo(files = depset([output]), runfiles = ctx.runfiles(files = [output]))]

# The models of `variant`, from `models` under the directory of `root` (its
# PDK_ROOT), each section of their libraries that `simulation`, the
# simulator's compiled configuration, names in a file of its own, its
# lengths in the netlists' unit of `spice_card_format`, the PDK's cards'
# facts, and with
# `mismatch` the cells that it lists taking their mismatch from each
# instance, and those of `estimates`, the binaries of Ledare's estimates of
# a mismatch that the models don't draw, by each estimate's form, which
# reads no coefficient; and in both, the estimate of each finger's stress of
# `stress`, the part of each of Ledare's estimates of it that holds its
# coefficients, written into the subcircuits that the configuration names,
# for the MOSFET classes of `descriptor`: a directory laid out as the PDK's
# root, whose files simulations include.
pdk_models = rule(
    implementation = _pdk_models_impl,
    attrs = {
        "descriptor": attr.label(allow_single_file = True, mandatory = True),
        "estimates": attr.label_list(allow_files = [".binpb"]),
        "mismatch": attr.bool(default = False),
        "models": attr.label(mandatory = True),
        "root": attr.label(allow_single_file = True, mandatory = True),
        "simulation": attr.label(allow_single_file = True, mandatory = True),
        "spice_card_format": attr.label(allow_single_file = [".binpb"], mandatory = True),
        "stress": attr.label_list(allow_files = [".binpb"]),
        "variant": attr.string(mandatory = True),
        "_tool": attr.label(default = "//ledare/toolbox/ngspice/models:models_tool", executable = True, cfg = "exec"),
    },
)
