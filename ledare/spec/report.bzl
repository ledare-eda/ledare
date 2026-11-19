"""A spec check's reports: build actions that check a block against its spec.

Of a Python spec, ledare/spec/runner.py writes each shard's; of a spec of
data, the runner does (ledare/spec/runner, `spec_runner report`), from its
pool's extractions, each shard's cases dealt as runner.py deals them.
"""

load("//ledare:block_info.bzl", "LedareBlockInfo")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//ledare:users.bzl", "USERS")
load("//ledare/layout:layout.bzl", "LedareLayoutInfo")
load("//ledare/spec/runner:runner.bzl", "LedareSpecDataInfo")
load(":simulation.bzl", "RunnerPoolInfo", "SimulationsInfo", "block_arguments", "runner_files", "spec_cells", "spec_data_of")

visibility(USERS)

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
    ] + ["--unsimulated=" + kind for kind in sorted(info.unsimulated)] + [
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
    pdk = ctx.attr.pdk
    simulations = ctx.attr.simulations[SimulationsInfo]
    shards = ctx.attr.shards
    if ctx.attr.shards_as:
        # As many as the reports of the check that it is compared with.
        shards = len(ctx.attr.shards_as[DefaultInfo].files.to_list())
    if shards < 1:
        fail("%s: a spec check has at least one shard, not %d" % (ctx.label, shards))
    of_data = spec_data_of(ctx, info)
    if of_data:
        return [DefaultInfo(files = depset(_runner_reports(ctx, info, of_data.data, simulations, shards)))]
    cells = spec_cells(ctx.label, info, pdk, ctx.attr.layout)
    files = [
        ("--parameters-file", info.parameters_files[pdk]),
        ("--requirements-file", info.requirements_files[pdk]),
    ] + [
        (flag, file)
        for flag, file in (("--cells", cells), ("--extracted", ctx.file.extracted), ("--lvs", ctx.file.lvs))
        if file
    ]
    args = block_arguments(info, pdk) + ["--input-paths"] + [flag + "=" + file.path for flag, file in files]
    args.append("--simulation-manifest=" + simulations.manifest.path)
    args += ["--simulation-results=" + result.path for result in simulations.results]
    args += ["--simulation-mismatch-results=" + result.path for result in simulations.mismatch_results]
    inputs = [file for _, file in files] + [simulations.manifest] + simulations.results + simulations.mismatch_results
    reports = []
    for index in range(shards):
        report = ctx.actions.declare_file("%s_%d.txtpb" % (ctx.label.name, index))
        single_cpu_action(
            ctx,
            runner = ctx.attr.runner[DefaultInfo].files_to_run,
            args = args + [
                "--shard-index=%d" % index,
                "--shard-count=%d" % shards,
                "--report=" + report.path,
            ],
            inputs = inputs,
            outputs = [report],
            mnemonic = "LedareSpecReport",
            progress_message = "Checking %{label} against its spec" + (", shard %d of %d" % (index + 1, shards) if shards > 1 else ""),
            # So that a check's message that prints a set of names, which
            # the report records, prints it in the same order in every run.
            env = {"PYTHONHASHSEED": "0"},
        )
        reports.append(report)
    return [DefaultInfo(files = depset(reports))]

# The reports of a spec check of `block` on `pdk`, before layout or, with
# `extracted` and `lvs`, after it: a build action per shard, each of which
# `runner` checks the spec in, on the results of `simulations`, writing a
# SpecReport textproto, `<name>_<shard>.txtpb`, whether or not the
# block meets its spec (ledare/spec/runner.py); of a spec of data, the
# runner, on its pool's extractions (`_runner_reports`). It reads the block's
# parameters and requirements on the process from the block's
# LedareBlockInfo, and for a block with a layout, the cells that its layout
# action drew, from the layout's LedareLayoutInfo (`spec_cells`), as the
# pool does. The check's test reads the reports
# (ledare/spec/reading.py), and so does its block's qualification table.
spec_report = rule(
    implementation = _spec_report_impl,
    attrs = {
        # The block's `name` (`name_library` for an unfinished block, or
        # for one without a spec), whose LedareBlockInfo says what to check.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The extracted netlist and the LVS report of its layout, for a
        # check after layout.
        "extracted": attr.label(allow_single_file = True),
        # The block's `name_<pdk>_layout`, for a block with a layout.
        "layout": attr.label(providers = [LedareLayoutInfo]),
        "lvs": attr.label(allow_single_file = True),
        "pdk": attr.string(mandatory = True),
        # Unread, beside `spec_data`, as the pool reads it (`spec_data_of`).
        "process": attr.string(),
        # Of a Python spec, the reports' program, ledare/spec/runner.py as a
        # binary that carries the block's code without its layout's
        # (`name_schematic`) and its PDK's descriptor, as the planner of
        # `simulations`, a binary of the same module, does.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        # The actions, among which the spec's methods at their conditions
        # are dealt (`ledare_block`'s `shard_count`).
        "shards": attr.int(default = 1),
        # Of a port's comparison, the Python check's reports, one a shard,
        # of which this check writes as many in place of `shards`, as the
        # comparison holds each shard to the Python's of its number
        # (ledare/spec/comparison.bzl): a block's or a variant's own
        # `shard_count`, which no provider carries.
        "shards_as": attr.label(),
        # The check's `<check>_simulations`.
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
        # Of a port's comparison, the spec of data that the runner checks
        # the block against, as its pool does (ledare/spec/comparison.bzl).
        "spec_data": attr.label(providers = [LedareSpecDataInfo]),
        # The runner, which writes a spec of data's reports.
        "_runner": attr.label(
            default = "//ledare/spec/runner:spec_runner",
            executable = True,
            cfg = "exec",
        ),
    },
)
