# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Expose the post-layout planner's first stage without solving the pool."""

load("//ledare/spec:simulation.bzl", "SimulationsInfo")

def _first_stage_impl(ctx):
    stage = ctx.attr.pool[SimulationsInfo].simulations[0]
    return [DefaultInfo(files = depset([stage]), runfiles = ctx.runfiles(files = [stage]))]

first_stage = rule(
    implementation = _first_stage_impl,
    attrs = {"pool": attr.label(mandatory = True, providers = [SimulationsInfo])},
)
