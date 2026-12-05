# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Aspect exposing `SimulationsInfo.listed == False` to `//ledare/spec/gate:pool_gate`."""

load("//ledare:internal.bzl", "INTERNAL")
load("//ledare/spec:simulation.bzl", "SimulationsInfo")

visibility(INTERNAL)

def _unlisted_pool_impl(target, ctx):
    if SimulationsInfo not in target or target[SimulationsInfo].listed:
        return []
    marker = ctx.actions.declare_file(ctx.label.name + "/pool_gate_unlisted")
    ctx.actions.write(
        output = marker,
        content = "%s: unlisted pool\n" % ctx.label,
    )
    return [OutputGroupInfo(pool_gate_unlisted = depset([marker]))]

unlisted_pool = aspect(
    implementation = _unlisted_pool_impl,
    doc = """Marks targets whose `SimulationsInfo.listed` is False in the
`pool_gate_unlisted` output group so `pool_gate` can skip unlisted layout
pools by an explicit configured signal while still refusing active pools that
emit no stage plan.""",
)
