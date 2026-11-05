"""A spec check's reports: build actions that check a block against its spec."""

load("//ic/ledare:block_info.bzl", "LedareBlockInfo")
load("//ic/ledare:single_cpu.bzl", "single_cpu_action")
load("//ic/ledare:users.bzl", "USERS")
load("//ic/ledare/layout:layout.bzl", "LedareLayoutInfo")
load(":simulation.bzl", "SimulationsInfo", "block_arguments", "spec_cells")

visibility(USERS)

def _spec_report_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    simulations = ctx.attr.simulations[SimulationsInfo]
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
    shards = ctx.attr.shards
    if shards < 1:
        fail("%s: a spec check has at least one shard, not %d" % (ctx.label, shards))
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
# block meets its spec (ic/ledare/spec/runner.py). It reads the block's
# parameters and requirements on the process from the block's
# LedareBlockInfo, and for a block with a layout, the cells that its layout
# action drew, from the layout's LedareLayoutInfo (`spec_cells`), as the
# pool does. The check's test reads the reports
# (ic/ledare/spec/reading.py), and so does its block's qualification table.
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
        # The reports' program, ic/ledare/spec/runner.py as a binary that
        # carries the block's code without its layout's (`name_schematic`),
        # its PDK's descriptor and scipy's quantiles (quantiles.py), which
        # the planner of `simulations`, a binary of the same module, leaves
        # out, as planning computes no statistic.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        # The actions, among which the spec's methods at their conditions
        # are dealt (`ledare_block`'s `shard_count`).
        "shards": attr.int(default = 1),
        # The check's `<check>_simulations`.
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
    },
)
