# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look as Bazel targets, `ledare_look` (proposals/done/looks.md, steps 3 to 5,
7 and 8; "The target"): a look's file, which says which simulations of a
block to read and which columns of their waveforms, checked against the
block; a pool of its own, of its queries that simulate, where its target
`plans`; the listing of its queries' calls of each pool's first planning
round, the electromigration pool's of its activities' queries among them,
and of its own pool's sessions, `<name>_plan`; its tables, `<name>`; and
`<name>_python`, which runs a script with PyArrow on them.

It is a symbolic macro defined in package //ledare, beside ledare.bzl and not
in it, as Bazel checks the references of a symbolic macro's targets from the
package that defines the macro, and a block's pools are private to the
block's package and visible to //ledare alone; a block's provider carries
none of them, so the macro derives their labels from the block's and the
PDK's names, by the functions that ledare.bzl declares them by
(block_targets.bzl): of an unfinished block's or variant's library,
`<name>_library`, from `<name>`, which its targets are declared under.
Other packages load it through //ledare/spec/look:look.bzl, as a sweep's is
loaded through //ledare/sweep:sweep.bzl (decisions/blocks.md,
"`ledare_block` and `ledare_variant` are Bazel symbolic macros, ...").
"""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load("//ledare:runfiles.bzl", "rlocationpath")
load("//ledare/spec:simulation.bzl", "RunnerPoolInfo", "SimulationsInfo", "pool_files", "spec_data_of", "spec_pool")
load(":block_info.bzl", "LedareBlockInfo", "check_process")
load(":block_targets.bzl", "block_name", "block_under_test_files_name", "checks_name", "electromigration_pool_name", "extraction_name", "layout_name", "lvs_report_name", "postlayout_pool_name", "schematic_circuit_name", "spec_pool_name")
load(":internal.bzl", "INTERNAL")
load(":single_cpu.bzl", "single_cpu_action")

visibility(INTERNAL)

# The pools of a block's that a look's queries read, by the word that its
# target's `reads` names each by: of a test's query, the spec's pool; of an
# activity's, the electromigration pool.
_READS = ["spec", "electromigration"]

def _first_round_draws(info):
    """Whether a spec pool's first planning round of `info`'s schematic draws.

    It does of a variant whose children's forms are extracted, or a
    child's that carries forms of its own whose round draws, as its block
    under test reads a child's extracted netlist (proposals/done/looks.md, "The
    target").

    Args:
      info: The block's LedareBlockInfo.

    Returns:
      Whether it does.
    """
    pending = [info]
    for _ in range(64):
        if not pending:
            return False
        found = pending.pop()
        for field, form in getattr(found, "child_forms", {}).items():
            if form == "extracted":
                return True
            child = found.children.get(field)
            if child and getattr(child.info, "carries_forms", False):
                pending.append(child.info)
    fail("%s: its children carry forms more than 64 deep" % info.block)

def _look_arguments(ctx, block):
    """What every command of the look's program takes, and its Files.

    Args:
      ctx: The rule's context, with `block`, `pdk`, `src`, `reads`, `plans`
        and `postlayout`.
      block: The File of the block under test that it reads, of the pool
        that it reads.

    Returns:
      A struct of `args` and `inputs`, and `data`, the block's spec of data.
    """
    info = ctx.attr.block[LedareBlockInfo]
    check_process(info, ctx.attr.pdk)
    of_data = spec_data_of(info)
    if not of_data:
        fail("%s: %s has no spec, so it has no test or activity that a look reads" % (ctx.label, info.block))
    data = of_data.data
    return struct(
        info = info,
        args = [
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
        ),
        inputs = [ctx.file.src, data.bench, data.spec, data.descriptors, block] + [found.description for found in data.types],
    )

def _printed(ctx, out):
    """An executable that prints `out`, and its runfiles."""
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(run, "\n".join([
        "#!/bin/sh",
        "cat '%s'" % out.short_path,
        "",
    ]), is_executable = True)
    return DefaultInfo(executable = run, files = depset([out]), runfiles = ctx.runfiles(files = [out]))

def _electromigration(ctx):
    """The electromigration pool that a look's activities' queries read, or None.

    Its first round publishes which conditions each stored entry stands for
    and each path's vector (`SimulationsInfo.entries`), which `<name>_plan`
    and the tables read. Where the PDK doesn't list the electromigration
    check, the pool is empty, and a look that reads it fails to build.

    Args:
      ctx: The rule's context, with `electromigration_pool` and `pdk`.

    Returns:
      The pool's SimulationsInfo, or None of a look that reads no activity.
    """
    if not ctx.attr.electromigration_pool:
        return None
    found = ctx.attr.electromigration_pool[SimulationsInfo]
    if not found.listed:
        fail("%s: %s doesn't list the electromigration check, so the block's pool of activities on it is empty, and a query of an activity reads nothing: remove \"electromigration\" from reads, and the queries of activities" % (ctx.label, ctx.attr.pdk))
    return found

def _look_check_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]

    # An activity's pool is empty where the PDK doesn't list its check, so a
    # query of an activity there reads nothing. The check reads nothing of
    # the pool, whose first round reads the layout's circuit of a block with
    # a layout: it can't prove an activity's `where`, which the tables and
    # `<name>_plan` hold.
    _electromigration(ctx)

    # The block under test of the block's spec pool before layout, which its
    # first round writes before it plans, before its children's forms are
    # spliced into it, of a variant that carries them: built alone, it plans
    # nothing, solves nothing and draws nothing, as the spliced one would
    # draw each child whose form is extracted. A net that only an extracted
    # child has the check leaves to the tables' action, which reads the pool
    # (`--spliced`).
    pool = ctx.attr.spec_pool[RunnerPoolInfo]
    given = _look_arguments(ctx, pool.unspliced_block_under_test)

    # The first planning round of the schematic's spec pool, its stage 0's
    # simulations, where a test's query reads it, and of the look's own pool
    # on the schematic, where the target plans one, each where the round
    # draws no layout: it plans, through each type's program, and solves
    # nothing.
    first = []
    own = []
    if not _first_round_draws(info):
        if "spec" in ctx.attr.reads:
            first = [ctx.attr.spec_pool[SimulationsInfo].simulations[0]]
        if ctx.attr.plans:
            own = [ctx.attr.own_pool[SimulationsInfo].simulations[0]]
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    single_cpu_action(
        ctx,
        runner = ctx.attr._look[DefaultInfo].files_to_run,
        args = ["check"] + given.args + _selection_arguments(ctx, info) + [
            "--first-simulations=" + found.path
            for found in first
        ] + [
            "--own-first-simulations=" + found.path
            for found in own
        ] + ["--out=" + out.path],
        inputs = given.inputs + first + own,
        outputs = [out],
        mnemonic = "LedareLookCheck",
        progress_message = "Checking %{label}",
    )
    return [_printed(ctx, out)]

def _read_pool(ctx):
    """The spec pool that a look's test's queries read, or None.

    Args:
      ctx: The rule's context, with `reads`, `postlayout`, `spec_pool` and
        `postlayout_pool`.

    Returns:
      The pool's target, after layout where `postlayout`, or None of a look
      that reads no test.
    """
    if "spec" not in ctx.attr.reads:
        return None
    return ctx.attr.postlayout_pool if ctx.attr.postlayout else ctx.attr.spec_pool

def _own_pool(ctx):
    """The pool of the look's own that its queries that simulate read, or None.

    Args:
      ctx: The rule's context, with `plans`, `postlayout`, `own_pool` and
        `own_postlayout_pool`.

    Returns:
      The pool's target, of the extracted netlist where `postlayout`, else
      of the schematic's; None of a look that plans no pool.
    """
    if not ctx.attr.plans:
        return None
    return ctx.attr.own_postlayout_pool if ctx.attr.postlayout else ctx.attr.own_pool

def _selection_arguments(ctx, info):
    """The look's program's arguments that select the spec's tests that its pool runs.

    The pool that the look's queries of tests read is its pool after layout
    of a look after layout, else the spec pool before layout, whose tests
    the look's program selects as the runner selects them: those that its
    target's tests name, but those that the block's unsimulated leaves out
    and, before layout, those that need the drawn layout, which a block with
    a layout leaves to its check after layout. The check, the plan's listing
    and the tables are each given the same, so that they choose alike.

    Args:
      ctx: The rule's context, with `postlayout`, `postlayout_pool` and
        `spec_pool`.
      info: The block's LedareBlockInfo.

    Returns:
      `--test` of each test that the pool plans alone, as a report names it,
      none of a pool of every test; `--unsimulated` of each simulation that
      the block's checks leave out; `--defer-layout` of a pool that leaves
      the tests that need the drawn layout to the check after layout; and
      `--layout` of a block with a layout.
    """
    tested = ctx.attr.postlayout_pool if ctx.attr.postlayout and ctx.attr.postlayout_pool else ctx.attr.spec_pool
    pool = tested[RunnerPoolInfo]
    return ["--test=" + test for test in pool.tests] + [
        "--unsimulated=" + kind
        for kind in sorted(info.unsimulated)
    ] + (["--defer-layout"] if pool.defers_layout else []) + (["--layout"] if info.layout else [])

def _look_plan_impl(ctx):
    pool = _read_pool(ctx)
    own = _own_pool(ctx)
    electromigration = _electromigration(ctx)

    # The block under test of the pool that the test's queries or those
    # that simulate read, else, of a look of activities alone, the spec
    # pool's before its children's forms are spliced into it, which draws
    # nothing, as an activity's calls are read of the electromigration
    # pool's entries.
    if pool or own:
        block = (pool or own)[RunnerPoolInfo].block_under_test
    else:
        block = ctx.attr.spec_pool[RunnerPoolInfo].unspliced_block_under_test
    given = _look_arguments(ctx, block)

    # Of each pool that a query reads, its first planning round's
    # simulations, which plan and solve nothing; and of the look's own, its
    # stage 0's index too, which its compile action writes, and the index
    # of the block's spec pool's first round of the same netlist, against
    # whose sessions the listing holds the look's.
    first = [pool[SimulationsInfo].simulations[0]] if pool else []
    owned = []
    if own:
        checked = ctx.attr.postlayout_pool if ctx.attr.postlayout else ctx.attr.spec_pool
        owned = [
            ("--own-first-simulations", own[SimulationsInfo].simulations[0]),
            ("--own-first-compiled", own[SimulationsInfo].compiled[0]),
            ("--check-first-compiled", checked[SimulationsInfo].compiled[0]),
        ]

    # Of the electromigration pool, what its first round published of its
    # entries and its stage's simulations, which its planning action writes
    # of the layout's circuit of a block with a layout, which it builds:
    # nothing solves.
    if electromigration:
        owned += [
            ("--electromigration-entries", electromigration.entries),
            ("--electromigration-first-simulations", electromigration.simulations[0]),
        ]
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    single_cpu_action(
        ctx,
        runner = ctx.attr._look[DefaultInfo].files_to_run,
        args = ["plan"] + given.args + _selection_arguments(ctx, given.info) + [
            "--first-simulations=" + found.path
            for found in first
        ] + [
            flag + "=" + found.path
            for flag, found in owned
        ] + [
            "--out=" + out.path,
        ],
        inputs = given.inputs + first + [found for _, found in owned],
        outputs = [out],
        mnemonic = "LedareLookPlan",
        progress_message = "Listing the calls of %{label}",
    )
    return [_printed(ctx, out)]

def _look_tables_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pool = _read_pool(ctx)
    own = _own_pool(ctx)
    electromigration = _electromigration(ctx)

    # The block under test of the pool that the tables read, the spec's or
    # the look's own, else, of a look of activities alone, the spec pool's
    # before its children's forms are spliced into it, built alone, which
    # draws nothing.
    if pool or own:
        block = (pool or own)[RunnerPoolInfo].block_under_test
    else:
        block = ctx.attr.spec_pool[RunnerPoolInfo].unspliced_block_under_test
    given = _look_arguments(ctx, block)
    args = ["tables"] + given.args + _selection_arguments(ctx, info)
    inputs = list(given.inputs)

    # Of the spec's pool that a test's query reads, `--manifest` and the
    # others, and of the look's own, the same, each `--own-...`.
    for read, prefix in [(pool, "--"), (own, "--own-")]:
        if not read:
            continue
        found = read[SimulationsInfo]
        runner = read[RunnerPoolInfo]
        files = pool_files(found)

        # The last round's plan orders the action after the removal of the
        # pool's stale results, as every reader outside the pool is
        # (stale_results.bzl).
        args += [prefix + "manifest=" + found.manifest.path, prefix + "extracted=" + runner.extracted.path] + [
            prefix + argument.removeprefix("--")
            for argument in files.args
        ]
        inputs += [found.manifest, runner.extracted] + files.files

    # Of the electromigration pool that an activity's query reads, the
    # same, each `--electromigration-...`, but its extractions, as no type
    # extracts its activities, and with what its first round published of
    # its entries.
    if electromigration:
        files = pool_files(electromigration)
        args += [
            "--electromigration-manifest=" + electromigration.manifest.path,
            "--electromigration-entries=" + electromigration.entries.path,
        ] + [
            "--electromigration-" + argument.removeprefix("--")
            for argument in files.args
        ]
        inputs += [electromigration.manifest, electromigration.entries] + files.files
    out = ctx.actions.declare_directory(ctx.label.name)
    single_cpu_action(
        ctx,
        runner = ctx.attr._look[DefaultInfo].files_to_run,
        args = args + [
            "--block-label=" + str(info.block),
            "--pdk=" + ctx.attr.pdk,
            "--out=" + out.path,
        ],
        inputs = inputs,
        outputs = [out],
        mnemonic = "LedareLookTables",
        progress_message = "Writing the tables of %{label}",
    )
    return [DefaultInfo(files = depset([out]))]

def _look_python_main_impl(ctx):
    out = ctx.outputs.out
    ctx.actions.write(out, "\n".join([
        '"""The main of %s, generated by ledare_look (ledare/look.bzl): runs a' % ctx.label.name.removesuffix("_main"),
        'script, or a line given with -c, on the look\'s tables (ledare/spec/look/python.py)."""',
        "",
        "from ledare.spec.look.python import main",
        "",
        "main(%r)" % rlocationpath(ctx, ctx.file.tables),
        "",
    ]))
    return [DefaultInfo(files = depset([out]))]

# The main of a look's `<name>_python`, generated so that it names the
# look's tables by their runfiles path: run with `bazel run`, as a test's
# data or from bazel-bin, the program finds them with no argument
# (ledare/spec/look/python.py).
_look_python_main = rule(
    implementation = _look_python_main_impl,
    attrs = {
        # `<name>_python_main.py`, a label that py_binary's main takes.
        "out": attr.output(mandatory = True),
        "tables": attr.label(mandatory = True, allow_single_file = True),
    },
)

# What every rule of a look's takes: its file, its block and PDK, the
# sources that its target states, and the block's pools that it reads.
_LOOK_ATTRS = {
    # The block, a variant or a sweep's variant, or the library of an
    # unfinished one, whose LedareBlockInfo gives its spec of data.
    "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
    # The block's `<block>_<pdk>_electromigration_simulations`, of a look
    # that reads activities, whether the PDK lists its check.
    "electromigration_pool": attr.label(providers = [SimulationsInfo]),
    # The look's own pool, `<name>_simulations`, of its queries that
    # simulate, on the schematic, where its target plans one: the tables
    # read it before layout, and the check its first planning round.
    "own_pool": attr.label(providers = [RunnerPoolInfo, SimulationsInfo]),
    # The look's own pool after layout, `<name>_postlayout_simulations`, of
    # the extracted netlist, where its target plans one after layout.
    "own_postlayout_pool": attr.label(providers = [RunnerPoolInfo, SimulationsInfo]),
    "pdk": attr.string(mandatory = True),
    "plans": attr.bool(),
    "postlayout": attr.bool(),
    # The block's `<block>_<pdk>_postlayout_simulations`, of a look after
    # layout that reads tests or plans a pool of its own, which the
    # extracted netlist gives, and which a block without a layout lacks, so
    # that the look fails to build, naming it.
    "postlayout_pool": attr.label(providers = [RunnerPoolInfo, SimulationsInfo]),
    "reads": attr.string_list(),
    # The block's `<block>_<pdk>_simulations`, whose block under test and
    # first planning round the check reads, and whose rounds the tables of
    # a look before layout read.
    "spec_pool": attr.label(mandatory = True, providers = [RunnerPoolInfo, SimulationsInfo]),
    "src": attr.label(mandatory = True, allow_single_file = [".look"]),
    "_look": attr.label(
        default = "//ledare/spec/look:look",
        executable = True,
        cfg = "exec",
    ),
}

# A look's check, `<name>_check`, the one target of a look's that isn't
# `manual`: a test that passes where its action checked the look's file
# against the block's bench and spec, the block under test of its spec pool
# before layout, as it is before its children's forms are spliced into it,
# its PDK's conditions and its schematic, and the sources that the target
# states, and each test's query's terms and window against the first
# planning round of the schematic's spec pool, and each query's that
# simulates against the look's own pool's on the schematic, each where that
# round draws no layout (ledare/spec/look). It solves nothing and draws
# nothing. What it
# doesn't prove, the tables' action holds: a path inside the block that only
# an extracted netlist has, the post-layout pool's or the spliced children's,
# which it reports as left there, and what the round doesn't plan. Of the
# spec's tests, it lets a query read those alone that the pool that it reads
# runs, as its RunnerPoolInfo's `tests` and `defers_layout` and the block's
# `unsimulated` select them (`_selection_arguments`), as the plan's listing
# and the tables do. Small: one action of the look's program, which the
# test's script only reads.
_look_check_test = rule(
    implementation = _look_check_impl,
    test = True,
    attrs = _LOOK_ATTRS,
)

# A look's listing of its queries' calls, `<name>_plan`, `manual`: of its
# test's queries, its queries that simulate and its activities' queries,
# each call with its id and its condition as written and as simulated, and
# its first stage's simulations, of the first planning round of the pool
# that it reads, the block's spec pool, the look's own or the block's
# electromigration pool, of whose first round it reads what it published of
# its entries, an activity's call with its stored entry; and of the look's
# own pool, each of its first round's sessions, by its request's digest, and
# whether its digest and set of models are in the first round of the
# block's spec pool of the same netlist. It solves nothing. It builds what
# those rounds need: after layout a layout, its extraction and its LVS, and
# of an activity's query of a block with a layout, the layout's circuit,
# which the electromigration pool's first round reads.
_look_plan = rule(
    implementation = _look_plan_impl,
    executable = True,
    attrs = _LOOK_ATTRS,
)

# A look's tables, `<name>`, `manual`: a directory of Arrow IPC files of its
# test's queries, of the spec pool that it reads, of its queries that
# simulate, of its own pool, and of its activities' queries, of the block's
# electromigration pool, with what its first round published of its
# entries, each of which it builds where it isn't built (ledare/spec/look,
# tables.rs, activity_rows.rs).
_look_tables = rule(
    implementation = _look_tables_impl,
    attrs = _LOOK_ATTRS,
)

def _ledare_look_impl(name, visibility, src, block, pdk, reads, plans, simulation_stages, postlayout):
    for pool in reads:
        if pool not in _READS:
            fail("%s: reads names the block's pools that its queries read, of %s, not %r" % (native.package_relative_label(name), ", ".join(_READS), pool))
    if len(reads) != len({pool: None for pool in reads}):
        fail("%s: reads names a pool twice" % native.package_relative_label(name))
    if simulation_stages < 1:
        fail("%s: simulation_stages is the stages of a pool of the look's own, 1 or more" % native.package_relative_label(name))

    # The name that the block's targets are declared under: of an
    # unfinished block's or variant's library, `<name>_library`, `<name>`
    # (`block_name`).
    named = block_name(block.name)
    checks = checks_name(named, pdk)

    # A pool of the look's own, of its queries that simulate, where its
    # target plans one: the spec pool's rule given the look, in the stages
    # that the target states and with none of a check's filters, of what its
    # block's check's pool takes, the circuit from the block's schematic, and
    # the child forms of a variant that carries them, through the variant's
    # `<name>_block_under_test_files`, which the rule reads where the
    # variant carries forms alone (proposals/done/looks.md, step 8). The pool on
    # the schematic is the check's first planning round's, and the tables'
    # before layout; after layout, a second, of the extracted netlist, the
    # block's layout, its extraction and its LVS, as its check after layout
    # takes them, of which `<name>_plan` and the tables read.
    own_pool = None
    own_postlayout_pool = None
    if plans:
        own = dict(
            stages = simulation_stages,
            testonly = True,
            block = block,
            pdk = pdk,
            look = src,
            look_postlayout = postlayout,
            circuit = block.same_package_label(schematic_circuit_name(checks)),
            tags = ["manual"],
            visibility = visibility,
        )
        own_pool = name + "_simulations"
        spec_pool(
            name = own_pool,
            base_block_under_test_files = block.same_package_label(block_under_test_files_name(named)),
            splice = Label("//ledare/spec/dut:splice"),
            **own
        )
        if postlayout:
            own_postlayout_pool = name + "_postlayout_simulations"
            spec_pool(
                name = own_postlayout_pool,
                layout = block.same_package_label(layout_name(checks)),
                extraction = block.same_package_label(extraction_name(checks)),
                lvs = block.same_package_label(lvs_report_name(checks)),
                **own
            )
    common = dict(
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
        own_pool = ":" + own_pool if own_pool else None,
        own_postlayout_pool = ":" + own_postlayout_pool if own_postlayout_pool else None,
        visibility = visibility,
    )
    _look_check_test(
        name = name + "_check",
        size = "small",
        **common
    )
    _look_plan(
        name = name + "_plan",
        tags = ["manual"],
        **common
    )
    _look_tables(
        name = name,
        tags = ["manual"],
        **common
    )

    # `<name>_python`, `manual`: a script, or a line given with -c, with
    # PyArrow and numpy, on the tables, which it depends on, so that one
    # `bazel run` builds and reads them (proposals/done/looks.md, step 5).
    _look_python_main(
        name = name + "_python_main",
        testonly = True,
        out = name + "_python_main.py",
        tables = ":" + name,
        tags = ["manual"],
    )
    py_binary(
        name = name + "_python",
        testonly = True,
        srcs = [":" + name + "_python_main.py"],
        main = ":" + name + "_python_main.py",
        data = [":" + name],
        python_version = PYTHON_VERSION,
        tags = ["manual"],
        visibility = visibility,
        deps = [Label("//ledare/spec/look:python")],
    )

ledare_look = macro(
    implementation = _ledare_look_impl,
    doc = """A look of a block on one of its PDKs: a `.look` file, which says which
simulations to read and which columns of their waveforms (proposals/done/looks.md).
Every target is `testonly`. With `plans`, a pool of the look's own plans its
queries that simulate, `<name>_simulations`, and after layout
`<name>_postlayout_simulations`, each `manual`. `<name>_check`, a test that
isn't `manual`, checks the file against the block, the sources that the target
states and the first planning round of the block's spec pool and of the look's
own, and solves and draws nothing; `<name>_plan`, `manual`, lists each query's
calls of the first planning round of the pool that it reads, the electromigration
pool's of an activity's query among them, and the look's own pool's sessions,
each with whether it is in the block's check's first round; `<name>`, `manual`,
is its tables, a directory of Arrow IPC files, which builds the pools that it
reads; and `<name>_python`, `manual`, runs a Python script, or a line
given with `-c`, with PyArrow and numpy and the tables' directory as its first
argument (docs/looks.md).""",
    attrs = {
        "block": attr.label(
            mandatory = True,
            configurable = False,
            doc = "A block, a variant or a sweep's variant, or the library of an unfinished one, `<name>_library`, whose targets the look finds under `<name>`.",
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
