# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look as Bazel targets, `ledare_look` (proposals/looks.md, step 3; "The
target"): a look's file, which says which simulations of a block to read and
which columns of their waveforms, checked against the block, and, in later
steps, its tables.

It is a symbolic macro defined in package //ledare, beside ledare.bzl and not
in it, as Bazel checks the references of a symbolic macro's targets from the
package that defines the macro, and a block's pools are private to the
block's package and visible to //ledare alone; a block's provider carries
none of them, so the macro derives their labels from the block's and the
PDK's names, by the functions that ledare.bzl declares them by
(block_targets.bzl). Other packages load it through
//ledare/spec/look:look.bzl, as a sweep's is loaded through
//ledare/sweep:sweep.bzl (decisions/blocks.md, "`ledare_block` and
`ledare_variant` are Bazel symbolic macros, ...").
"""

load("//ledare/spec:simulation.bzl", "RunnerPoolInfo", "SimulationsInfo", "spec_data_of")
load(":block_info.bzl", "LedareBlockInfo", "check_process")
load(":block_targets.bzl", "checks_name", "electromigration_pool_name", "postlayout_pool_name", "spec_pool_name")
load(":internal.bzl", "INTERNAL")
load(":single_cpu.bzl", "single_cpu_action")

visibility(INTERNAL)

# The pools of a block's that a look's queries read, by the word that its
# target's `reads` names each by: of a test's query, the spec's pool; of an
# activity's, the electromigration pool.
_READS = ["spec", "electromigration"]

def _look_check_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    of_data = spec_data_of(info)
    if not of_data:
        fail("%s: %s has no spec, so it has no test or activity that a look reads" % (ctx.label, info.block))
    data = of_data.data

    # An activity's pool is empty where the PDK doesn't list its check, so a
    # query of an activity there reads nothing.
    if ctx.attr.electromigration_pool and not ctx.attr.electromigration_pool[SimulationsInfo].listed:
        fail("%s: %s doesn't list the electromigration check, so the block's pool of activities on it is empty, and a query of an activity reads nothing: remove \"electromigration\" from reads, and the queries of activities" % (ctx.label, pdk))

    # The block under test of the block's spec pool before layout, which its
    # first round writes before it plans, before its children's forms are
    # spliced into it, of a variant that carries them: built alone, it plans
    # nothing, solves nothing and draws nothing, as the spliced one would
    # draw each child whose form is extracted. A path inside the block that
    # only the spliced netlist has the check leaves to the tables' action,
    # which reads the pool (`--spliced`).
    block = ctx.attr.spec_pool[RunnerPoolInfo].unspliced_block_under_test

    # The pool that the look's queries of tests read, after layout its pool
    # after layout, else the spec pool before layout, whose tests the check
    # selects as the runner selects them: those that its target's tests name,
    # but those that the block's unsimulated leaves out and, before layout,
    # those that need the drawn layout, which a block with a layout leaves to
    # its check after layout.
    tested = ctx.attr.postlayout_pool if ctx.attr.postlayout and ctx.attr.postlayout_pool else ctx.attr.spec_pool
    pool = tested[RunnerPoolInfo]
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    single_cpu_action(
        ctx,
        runner = ctx.attr._look[DefaultInfo].files_to_run,
        args = [
            "check",
            "--look=" + ctx.file.src.path,
            "--bench=" + data.bench.path,
            "--spec=" + data.spec.path,
            "--descriptors=" + data.descriptors.path,
            "--parameters-type=" + data.parameters_message,
            "--requirements-type=" + data.requirements_message,
            "--block=" + block.path,
        ] + [
            "--type=%s=%s" % (found.name, found.description.path)
            for found in data.types
        ] + [
            "--reads=" + pool
            for pool in ctx.attr.reads
        ] + (["--plans"] if ctx.attr.plans else []) + (["--postlayout"] if ctx.attr.postlayout else []) + (
            ["--spliced"] if getattr(info, "carries_forms", False) else []
        ) + [
            "--test=" + test
            for test in pool.tests
        ] + [
            "--unsimulated=" + kind
            for kind in sorted(info.unsimulated)
        ] + (["--defer-layout"] if pool.defers_layout else []) + (["--layout"] if info.layout else []) + [
            "--out=" + out.path,
        ],
        inputs = [ctx.file.src, data.bench, data.spec, data.descriptors, block] + [found.description for found in data.types],
        outputs = [out],
        mnemonic = "LedareLookCheck",
        progress_message = "Checking %{label}",
    )
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(run, "\n".join([
        "#!/bin/sh",
        "cat '%s'" % out.short_path,
        "",
    ]), is_executable = True)
    return [DefaultInfo(executable = run, runfiles = ctx.runfiles(files = [out]))]

# A look's check, `<name>_check`, the one target of a look's that isn't
# `manual`: a test that passes where its action checked the look's file
# against the block's bench and spec, the block under test of its spec pool
# before layout, its PDK's conditions and its schematic, and the sources that
# the target states (ledare/spec/look). It plans no round and draws nothing:
# it reads the block's pools that the target names by their providers, at
# analysis alone, but the block under test of its spec pool before layout as
# it is before its children's forms are spliced into it. What it doesn't
# prove, the tables' action holds (proposals/looks.md, step 4): a path inside
# the block that only an extracted netlist has, the post-layout pool's or the
# spliced children's, which it reports as left there. Of the spec's tests, it
# lets a query read those alone that the pool that it reads runs, as its
# RunnerPoolInfo's `tests` and `defers_layout` and the block's `unsimulated`
# select them. Small: one action of the look's program, which the test's
# script only reads.
_look_check_test = rule(
    implementation = _look_check_impl,
    test = True,
    attrs = {
        # The block, a variant or a sweep's variant, whose LedareBlockInfo
        # gives its spec of data.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The block's `<block>_<pdk>_electromigration_simulations`, of a look
        # that reads activities, whether the PDK lists its check.
        "electromigration_pool": attr.label(providers = [SimulationsInfo]),
        "pdk": attr.string(mandatory = True),
        "plans": attr.bool(),
        "postlayout": attr.bool(),
        # The block's `<block>_<pdk>_postlayout_simulations`, of a look after
        # layout that reads tests or plans a pool of its own, which the
        # extracted netlist gives, and which a block without a layout lacks,
        # so that the look fails to build, naming it.
        "postlayout_pool": attr.label(providers = [RunnerPoolInfo]),
        "reads": attr.string_list(),
        # The block's `<block>_<pdk>_simulations`, whose block under test the
        # check reads.
        "spec_pool": attr.label(mandatory = True, providers = [RunnerPoolInfo]),
        "src": attr.label(mandatory = True, allow_single_file = [".look"]),
        "_look": attr.label(
            default = "//ledare/spec/look:look",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _ledare_look_impl(name, visibility, src, block, pdk, reads, plans, simulation_stages, postlayout):
    for pool in reads:
        if pool not in _READS:
            fail("%s: reads names the block's pools that its queries read, of %s, not %r" % (native.package_relative_label(name), ", ".join(_READS), pool))
    if len(reads) != len({pool: None for pool in reads}):
        fail("%s: reads names a pool twice" % native.package_relative_label(name))
    if simulation_stages < 1:
        fail("%s: simulation_stages is the stages of a pool of the look's own, 1 or more" % native.package_relative_label(name))
    checks = checks_name(block.name, pdk)
    _look_check_test(
        name = name + "_check",
        size = "small",
        testonly = True,
        src = src,
        block = block,
        pdk = pdk,
        reads = reads,
        plans = plans,
        postlayout = postlayout,
        spec_pool = block.same_package_label(spec_pool_name(checks)),
        postlayout_pool = block.same_package_label(postlayout_pool_name(checks)) if (postlayout and ("spec" in reads or plans)) else None,
        electromigration_pool = block.same_package_label(electromigration_pool_name(checks)) if "electromigration" in reads else None,
        visibility = visibility,
    )

ledare_look = macro(
    implementation = _ledare_look_impl,
    doc = """A look of a block on one of its PDKs: a `.look` file, which says which
simulations to read and which columns of their waveforms (proposals/looks.md).
Every target is `testonly`. `<name>_check`, a test that isn't `manual`, checks
the file against the block and the sources that the target states, and draws
nothing; the tables, `<name>`, and the plan's listing, `<name>_plan`, come in
later steps.""",
    attrs = {
        "block": attr.label(
            mandatory = True,
            configurable = False,
            doc = "A block, a variant or a sweep's variant.",
        ),
        "pdk": attr.string(
            mandatory = True,
            configurable = False,
            doc = "One of the block's PDKs.",
        ),
        "plans": attr.bool(
            default = False,
            configurable = False,
            doc = "Whether a pool of the look's own plans its queries that simulate.",
        ),
        "postlayout": attr.bool(
            default = False,
            configurable = False,
            doc = "Whether a test's query reads the spec's pool after layout, and a pool of the look's own the extracted netlist.",
        ),
        "reads": attr.string_list(
            configurable = False,
            doc = "The block's pools that the queries read: \"spec\" of tests, \"electromigration\" of activities.",
        ),
        "simulation_stages": attr.int(
            default = 1,
            configurable = False,
            doc = "The stages of a pool of the look's own: 1 unless a measure's type searches, then what the block states.",
        ),
        "src": attr.label(
            mandatory = True,
            configurable = False,
            doc = "The look's file, `<name>.look`.",
        ),
    },
)
