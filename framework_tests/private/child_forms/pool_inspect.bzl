# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test helper exposing a spec pool's `BlockUnderTest`, stages, results, and
compiled request directories (`gate_artifacts`) for `specimens_test`."""

load("//ledare/spec:simulation.bzl", "RunnerPoolInfo", "SimulationsInfo")

def _pool_inspection_impl(ctx):
    sim_info = ctx.attr.pool[SimulationsInfo]
    pool_info = ctx.attr.pool[RunnerPoolInfo]
    gate = ctx.attr.pool[OutputGroupInfo].gate_artifacts.to_list()
    files = [pool_info.block_under_test]
    lines = ["block_under_test %s" % pool_info.block_under_test.short_path]
    for index, given in zip(sim_info.compiled, sim_info.simulations):
        lines.append("compiled %s" % index.short_path)
        lines.append("simulations %s" % given.short_path)
        files += [index, given]
    linked = {}
    for found in sim_info.results:
        for stage, directory in enumerate(found.directories):
            path = "%s/%s/%s_%d" % (ctx.label.package, ctx.label.name, found.set, stage)
            linked[path] = directory
            lines.append("results %s %d %s" % (found.set, stage, path))
    req_index = 0
    for artifact in gate:
        if artifact.is_directory and "_requests_" in artifact.basename:
            set_name = artifact.basename.partition("_requests_")[0]
            path = "%s/%s/requests_%d_%s" % (ctx.label.package, ctx.label.name, req_index, artifact.basename)
            linked[path] = artifact
            lines.append("requests %s %s" % (set_name, path))
            req_index += 1
    listed = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(listed, "\n".join(lines) + "\n")
    return [DefaultInfo(
        files = depset([listed]),
        runfiles = ctx.runfiles(files = files + [listed], symlinks = linked),
    )]

pool_inspection = rule(
    implementation = _pool_inspection_impl,
    attrs = {
        "pool": attr.label(mandatory = True, providers = [RunnerPoolInfo, SimulationsInfo]),
    },
)
