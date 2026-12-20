# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Select the first plan of each specimen for the structural survey."""

load("//ledare/spec:simulation.bzl", "SimulationsInfo")

visibility("private")

def _first_stages_impl(ctx):
    plans = [p[SimulationsInfo].simulations[0] for p in ctx.attr.pools]
    return [DefaultInfo(files = depset(plans), runfiles = ctx.runfiles(files = plans))]

first_stages = rule(
    implementation = _first_stages_impl,
    attrs = {"pools": attr.label_list(mandatory = True, providers = [SimulationsInfo])},
)
