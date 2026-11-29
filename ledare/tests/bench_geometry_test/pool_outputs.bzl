# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only helper rule exposing `SimulationsInfo.manifest` and `RunnerPoolInfo.block_under_test`."""

load("//ledare/spec:simulation.bzl", "RunnerPoolInfo", "SimulationsInfo")

def _pool_outputs_impl(ctx):
    sim = ctx.attr.simulations[SimulationsInfo]
    pool = ctx.attr.simulations[RunnerPoolInfo]
    return [
        DefaultInfo(files = depset([sim.manifest, pool.block_under_test])),
        OutputGroupInfo(
            manifest = depset([sim.manifest]),
            block_under_test = depset([pool.block_under_test]),
        ),
    ]

pool_outputs = rule(
    implementation = _pool_outputs_impl,
    attrs = {
        "simulations": attr.label(
            mandatory = True,
            providers = [SimulationsInfo, RunnerPoolInfo],
        ),
    },
)
