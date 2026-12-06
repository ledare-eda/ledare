# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test helper rules exposing a `spec_simulations` pool's first-round files
(`RunnerPoolInfo.first`, `first_inputs`, and round 0's `plans[0]`) so
`framework_tests` can inspect the runner's real schematic and post-layout
fixtures, views, and round-0 plans without running simulations; and its
extractions' and advances' calls (`extractions`, `advances`), which need its
simulations."""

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

def _pool_first_plans_impl(ctx):
    info = ctx.attr.pool[RunnerPoolInfo]
    if not info.plans:
        fail("%s: pool has no stage plans" % ctx.label)
    files = list(info.first_inputs.values()) + list(info.plans[0])
    return [
        DefaultInfo(
            files = depset(files),
            runfiles = ctx.runfiles(files = files),
        ),
    ]

pool_first_plans = rule(
    implementation = _pool_first_plans_impl,
    attrs = {
        "pool": attr.label(mandatory = True, providers = [RunnerPoolInfo]),
    },
)

def _pool_answered_requests_impl(ctx):
    info = ctx.attr.pool[RunnerPoolInfo]
    files = list(info.extractions.values()) + [
        file
        for calls in info.advances
        for file in calls.values()
    ]
    return [
        DefaultInfo(
            files = depset(files),
            runfiles = ctx.runfiles(files = files),
        ),
    ]

# A pool's extractions' and each later round's advances' calls
# (`RunnerPoolInfo.extractions` and `advances`), which name their plots in
# the pool's results: building them simulates the pool.
pool_answered_requests = rule(
    implementation = _pool_answered_requests_impl,
    attrs = {
        "pool": attr.label(mandatory = True, providers = [RunnerPoolInfo]),
    },
)
