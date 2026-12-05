# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A spec check's reports: build actions that check a block against its spec.

The runner writes each shard's (ledare/spec/runner, `spec_runner report`),
from its pool's extractions.
"""

load("//ledare:block_info.bzl", "LedareBlockInfo")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load(":simulation.bzl", "RunnerPoolInfo", "SimulationsInfo", "runner_files", "spec_data_of")

visibility(INTERNAL)

def _runner_reports(ctx, info, data, simulations, shards):
    """A spec check of data's reports, the runner's, one a shard.

    Args:
      ctx: The rule's context, with `_runner`.
      info: The block's LedareBlockInfo.
      data: The LedareSpecDataInfo of the spec of data that it checks the
        block against (`spec_data_of`).
      simulations: The pool's SimulationsInfo.
      shards: The check's shards.

    Returns:
      The Files of the reports, `<name>_<shard>.txtpb`, in their shards'
      order.
    """
    pool = ctx.attr.simulations[RunnerPoolInfo]
    named = runner_files(data)
    args = ["report"] + named.args + [
        "--block=" + pool.block_under_test.path,
    ] + ["--unsimulated=" + kind for kind in sorted(info.unsimulated)] + (
        # The tests that the pool left to the check after layout, which it
        # names in its reports.
        ["--defer-layout"] if pool.defers_layout else []
    ) + [
        # The tests that the pool planned alone, which it reports alone.
        "--test=" + test
        for test in pool.tests
    ] + [
        "--type=%s=%s" % (found.name, found.description.path)
        for found in data.types
    ] + ["--plan=" + simulations.manifest.path] + [
        "--results=" + found.path
        for found in simulations.results
    ] + [
        "--mismatch-results=" + found.path
        for found in simulations.mismatch_results
    ] + ["--extracted=" + pool.extracted.path]
    inputs = named.inputs + [pool.block_under_test, simulations.manifest, pool.extracted] + simulations.results + simulations.mismatch_results
    reports = []
    for index in range(shards):
        report = ctx.actions.declare_file("%s_%d.txtpb" % (ctx.label.name, index))
        single_cpu_action(
            ctx,
            runner = ctx.attr._runner[DefaultInfo].files_to_run,
            args = args + [
                "--shard-index=%d" % index,
                "--shard-count=%d" % shards,
                "--out=" + report.path,
            ],
            inputs = inputs,
            outputs = [report],
            mnemonic = "LedareRunnerReport",
            progress_message = "Checking %{label} against its spec" + (", shard %d of %d" % (index + 1, shards) if shards > 1 else ""),
        )
        reports.append(report)
    return reports

def _spec_report_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    simulations = ctx.attr.simulations[SimulationsInfo]
    shards = ctx.attr.shards
    if shards < 1:
        fail("%s: a spec check has at least one shard, not %d" % (ctx.label, shards))
    of_data = spec_data_of(info)
    if not of_data:
        fail("%s: %s has no spec, so it has no spec check" % (ctx.label, info.block))
    return [DefaultInfo(files = depset(_runner_reports(ctx, info, of_data.data, simulations, shards)))]

# The reports of a spec check of `block`, of its pool, `simulations`, before
# layout or after it: a build action per shard, each of which the runner
# writes a SpecReport textproto in, `<name>_<shard>.txtpb`, whether or not
# the block meets its spec, on the pool's extractions, each shard's cases
# dealt as the runner deals them (`_runner_reports`). The
# check's test reads the reports (ledare/spec/reading.py), and so does its
# block's qualification table.
spec_report = rule(
    implementation = _spec_report_impl,
    attrs = {
        # The block's `name` (`name_library` for an unfinished block, or
        # for one without a spec), whose LedareBlockInfo says what to check.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The actions, among which the spec's methods at their conditions
        # are dealt (`ledare_block`'s `shard_count`).
        "shards": attr.int(default = 1),
        # The check's `<check>_simulations`.
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
        # The runner, which writes the reports.
        "_runner": attr.label(
            default = "//ledare/spec/runner:spec_runner",
            executable = True,
            cfg = "exec",
        ),
    },
)
