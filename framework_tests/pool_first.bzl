# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test helper rule exposing a `spec_simulations` pool's first-round `Requests`
files (`RunnerPoolInfo.first`) so `framework_tests` can inspect the runner's
real schematic and post-layout fixtures without running simulations."""

load("//ledare/spec:simulation.bzl", "RunnerPoolInfo")

def _pool_first_requests_impl(ctx):
    files = list(ctx.attr.pool[RunnerPoolInfo].first.values())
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
