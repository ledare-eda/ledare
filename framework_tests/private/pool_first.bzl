# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test helper rules exposing a `spec_simulations` pool's first-round files
(`RunnerPoolInfo.first`, `first_inputs`, and round 0's `plans[0]`) so
`framework_tests` can inspect the runner's real schematic and post-layout
fixtures, views, and round-0 plans without running simulations; its
extractions' and advances' calls (`extractions`, `advances`), which need its
simulations; and every stage's index, simulations and results
(`pool_stages`), which a test reads through the index as the runner does."""

load("//ledare/spec:simulation.bzl", "RunnerPoolInfo", "SimulationsInfo")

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

def _pool_stages_impl(ctx):
    info = ctx.attr.pool[SimulationsInfo]
    files = []
    lines = []
    for index, simulations in zip(info.compiled, info.simulations):
        lines.append("compiled %s" % index.short_path)
        lines.append("simulations %s" % simulations.short_path)
        files += [index, simulations]
    linked = {}
    for found in info.results:
        for stage, directory in enumerate(found.directories):
            path = "%s/%s/%s_%d" % (ctx.label.package, ctx.label.name, found.set, stage)
            linked[path] = directory
            lines.append("results %s %d %s" % (found.set, stage, path))
    listed = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(listed, "\n".join(lines) + "\n")
    return [
        DefaultInfo(
            files = depset([listed]),
            runfiles = ctx.runfiles(files = files + [listed], symlinks = linked),
        ),
    ]

# A pool's stages as its readers are given them (`SimulationsInfo`): each
# stage's index and simulations, in order, and each set's results of each
# stage, in the runfiles under a name of its own, `<name>/<set>_<stage>`, as
# each stage's results are the solver target's in a configuration of the
# stage's own, under one path; and `<name>.txt`, which lists them, a line
# each: `compiled <path>`, `simulations <path>` and `results <set> <stage>
# <path>`, each path the file's or directory's in the runfiles of this
# repository. Building it simulates the pool.
pool_stages = rule(
    implementation = _pool_stages_impl,
    attrs = {
        "pool": attr.label(mandatory = True, providers = [SimulationsInfo]),
    },
)
