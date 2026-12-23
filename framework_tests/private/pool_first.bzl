# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test helper rules exposing a `spec_simulations` pool's first-round files
(`RunnerPoolInfo.first`, `first_inputs`, and round 0's `plans[0]`) so
`framework_tests` can inspect the runner's real schematic and post-layout
fixtures, views, and round-0 plans without running simulations; the
simulations that its first stage plans (`pool_first_stage`); the block
under test that it simulates (`pool_duts`); its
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

def _pool_first_stage_impl(ctx):
    stage = ctx.attr.pool[SimulationsInfo].simulations[0]
    return [DefaultInfo(files = depset([stage]), runfiles = ctx.runfiles(files = [stage]))]

# The file of the simulations that the pool's first stage plans, which it
# doesn't run.
pool_first_stage = rule(
    implementation = _pool_first_stage_impl,
    attrs = {
        "pool": attr.label(mandatory = True, providers = [SimulationsInfo]),
    },
)

def _pool_duts_impl(ctx):
    info = ctx.attr.pool[RunnerPoolInfo]
    files = [info.unspliced_block_under_test, info.block_under_test]
    return [
        DefaultInfo(
            files = depset(files),
            runfiles = ctx.runfiles(files = files),
        ),
    ]

# The block under test before its wiring is reduced to its `pex`
# (`RunnerPoolInfo.unspliced_block_under_test`), then the one that the pool
# simulates, the same file where it has all of it.
pool_duts = rule(
    implementation = _pool_duts_impl,
    attrs = {
        "pool": attr.label(mandatory = True, providers = [RunnerPoolInfo]),
    },
)

def _pool_full_dut_impl(ctx):
    block = ctx.attr.pool[RunnerPoolInfo].unspliced_block_under_test
    return [DefaultInfo(files = depset([block]), runfiles = ctx.runfiles(files = [block]))]

# The block under test alone before its wiring is reduced to its `pex`.
pool_full_dut = rule(
    implementation = _pool_full_dut_impl,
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

def _stages_listed(ctx, compiled, simulations, results):
    """A pool's stages' listing (`pool_stages`).

    Args:
      ctx: The rule's context.
      compiled: Each stage's index, in order.
      simulations: Each stage's file of simulations, in order.
      results: The results by set, a list of `struct(set, directories)`,
        each set's directories in the stages' order.

    Returns:
      Its DefaultInfo: the listing, and the files and directories that it
      names in the runfiles.
    """
    files = []
    lines = []
    for index, given in zip(compiled, simulations):
        lines.append("compiled %s" % index.short_path)
        lines.append("simulations %s" % given.short_path)
        files += [index, given]
    linked = {}
    for found in results:
        for stage, directory in enumerate(found.directories):
            path = "%s/%s/%s_%d" % (ctx.label.package, ctx.label.name, found.set, stage)
            linked[path] = directory
            lines.append("results %s %d %s" % (found.set, stage, path))
    listed = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(listed, "\n".join(lines) + "\n")
    return DefaultInfo(
        files = depset([listed]),
        runfiles = ctx.runfiles(files = files + [listed], symlinks = linked),
    )

def _pool_stages_impl(ctx):
    info = ctx.attr.pool[SimulationsInfo]
    return [_stages_listed(ctx, info.compiled, info.simulations, info.results)]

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

def _given_pool_stages_impl(ctx):
    compiled = []
    for stage, round in enumerate(ctx.attr.rounds):
        (index,) = [
            found
            for found in round[DefaultInfo].files.to_list()
            if found.basename == "compiled_%d.binpb" % stage
        ]
        compiled.append(index)
    directories = {}
    for results in ctx.attr.results:
        for directory in results[DefaultInfo].files.to_list():
            directories.setdefault(directory.basename.removesuffix("_results"), []).append(directory)
    return [_stages_listed(
        ctx,
        compiled,
        ctx.files.simulations,
        [struct(set = name, directories = found) for name, found in directories.items()],
    )]

# A `compiled_pool`'s stages, listed as `pool_stages` lists a pool's: its
# rounds, `<pool>_plan_<stage>`, which give each stage's index, its stages'
# results, `<pool>_results_<stage>`, each set's directory, and each stage's
# given file of simulations, each in the stages' order.
given_pool_stages = rule(
    implementation = _given_pool_stages_impl,
    attrs = {
        "results": attr.label_list(mandatory = True),
        "rounds": attr.label_list(mandatory = True),
        "simulations": attr.label_list(mandatory = True, allow_files = [".binpb"]),
    },
)
