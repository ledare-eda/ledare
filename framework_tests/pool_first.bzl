# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test helper rule exposing a `spec_simulations` pool's first-round `Requests`
and `CompileInputs` files (`RunnerPoolInfo.first` and `first_inputs`) so
`framework_tests` can inspect the runner's real schematic and post-layout
fixtures and views without running simulations."""

load("//ledare/spec:simulation.bzl", "RunnerPoolInfo")

def _pool_first_requests_impl(ctx):
    info = ctx.attr.pool[RunnerPoolInfo]
    files = list(info.first.values()) + list(info.first_inputs.values())
    return [
        DefaultInfo(
            files = depset(files),
            runfiles = ctx.runfiles(files = files),
        ),
    ]

pool_first_requests = rule(
    implementation = _pool_first_requests_impl,
    attrs = {
        "pool": attr.label(mandatory = True, providers = [RunnerPoolInfo]),
    },
)
