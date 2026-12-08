# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's sign-off reports on a PDK, one target whose actions are the runs
of the tools that the PDK's list names (docs/proposals/done/pdk_packages.md, "The
block's sign-off on a PDK").

`_signoff_reports` reads the PDK's list from `PdkInfo.checks` at analysis,
groups its entries into runs, one for each configured tool target that they
name (the user's decision 21), and declares each run's actions in today's
shape: the command lines, inputs, outputs and mnemonics that `layout_drc`,
`layout_signoff`, `circuit_signoff` and `_pool_report` declared, under
today's output names, so that each is the same action as before and a
cache hit (decisions/signoff.md, "Every check of a layout is a build action
that writes its report, ..."). The sign-off program's runs read the sign-off
tool's own configuration since 2.17, and the pool checks' runs their tools'
own since 2.14 to 2.16, the electromigration check's filled for each block
by its tool's filler, under the same output names (proposals/done/pdk_packages.md,
"Step 2's toolbox split").
"""

load("//ledare/layout:layout.bzl", "LedareCircuitInfo", "LedareLayoutInfo", "drc_actions")
load("//ledare/spec:simulation.bzl", "declared_sets", "drawn_or_circuit", "result_directories")
load(":block_info.bzl", "LedareBlockInfo", "check_process")
load(":internal.bzl", "INTERNAL")
load(":single_cpu.bzl", "single_cpu_action")

visibility(INTERNAL)

LedareReadingsInfo = provider(
    doc = "The readings of a block's pool, one file for each check that reads them.",
    fields = {
        "files": "Each check's file of its readings (ledare/signoff/readings.proto), by its key in `_POOL_CHECKS`.",
        "results": """The results directories whose plots the readings' periods
name (readings.proto's `Stored`), as the readings action took them, each in
its order: a struct of `pool`, the electromigration check's pool's, and
`channels`, the hot carrier check's pool of channels', each a list of
`struct(set, directories)` by the simulator's sets (`SimulationsInfo.results`),
whose positions `result_directories` gives.""",
    },
)

LedareSignoffReportsInfo = provider(
    doc = """A block's sign-off reports on a PDK, as `_signoff_reports` runs
the tools of the PDK's list: what the tables, the tests' arguments and a
sweep's entries read of them.""",
    fields = {
        "circuit_only": "Whether the runs are of a circuit alone, of a target without a layout.",
        "entries": """Dict from each key of the PDK's list, in its order, to a
struct of `status`, `title`, `reason` and `run`: `status` is "run" for an
entry whose tool ran, with its run; "unimplemented" (with the PDK's
`reason`) and "spec_held", which have no run; and "not_run", with why, for
an entry whose tool reads a layout of a circuit alone.""",
        "families": """Dict from each report family that a run of the list
answers, `drc`, `signoff` or a pool check's readings, to the run whose report
keeps today's per-check names: of the list's runs of the family, the one that
answers the family's own key, or else most keys, then by its tool's label
(`signoff_runs`). The sign-off table reads each family's report, and a
sweep's record holds it in its field of `VariantReport` named by the family;
a family that the list answers by no tool has no run and no report.""",
        "pdk": "The process.",
        "runs": """The runs, in the list's order, each a struct of `tool`
(the tool's Label), `shape`, `keys` (the list's keys that it answers),
`family` (its report family: `drc`, `signoff`, or a pool check's tool's
`readings`), `report` (the File that a table and a test read, under today's
name for the family's run in `families` and under `<target>/<key>/` for
another), `files` (DRC's directory of the decks' files, or None), `decks`
(DRC's compiled `drc.Decks`, which its run read and its judge holds the
report to, or None), `outputs` (every File that it writes and its readers
read), `config` (a depset of the tool's configuration Files: of DRC, its
judge-only configuration, which the test's judge and the table read; of the
sign-off tool, its one file, filled; of a pool check, what its program
reads) and `faulted` (whether its outputs come from an action that fails,
saying why).""",
    },
)

def _fault(ctx, outputs, message):
    """Declares `outputs` from an action that fails, saying `message`.

    A fault that the rule finds in one entry fails that run's outputs alone,
    and what reads them, in place of failing the target's analysis, so that
    the target's other runs and their readers build (docs/proposals/done/
    pdk_packages.md, "Each failure's scope").
    """
    ctx.actions.run_shell(
        outputs = outputs,
        arguments = [message],
        command = 'echo "$1" >&2; exit 1',
        mnemonic = "LedareSignoffFault",
        progress_message = "Refusing a sign-off run of %{label}",
    )

def _faulted_run(ctx, tool, keys, family, stem, why):
    """Declares a run's outputs, as its shape names them, from a failing action.

    `<stem>report.binpb`, and of DRC `<stem>files`, from an action that
    fails saying `why` of the run's keys (`_fault`).
    """
    report = ctx.actions.declare_file(stem + "report.binpb")
    outputs = [report]
    files = None
    if tool.shape == "drc":
        files = ctx.actions.declare_directory(stem + "files")
        outputs.append(files)
    _fault(ctx, outputs, "%s: %s, of %s: %s" % (ctx.label, ", ".join(keys) or family, tool.label, why))
    return struct(report = report, files = files, outputs = outputs, faulted = True)

def _memory(tool):
    """The memory that a tool's action reserves, as `single_cpu_action` takes it."""
    return tool.memory_mb or 512

def _drc_run(ctx, tool, layout, stem):
    """DRC's two actions (`drc_actions`), with today's outputs.

    The DRC package's run of `tool.decks` and Ledare's adaptation of its
    report, `<stem>report.binpb` and `<stem>files`, which read none of the
    tool's judge-only `config`, as what a deck's rules mean is the judge's.
    """
    report = ctx.actions.declare_file(stem + "report.binpb")
    files = ctx.actions.declare_directory(stem + "files")
    drc_actions(
        ctx,
        layout,
        stem + "report",
        report,
        files,
        runner = tool.program,
        adapter = tool.adapter,
        decks = tool.decks,
        mnemonic = tool.mnemonic,
        progress_message = tool.progress_message,
        adapter_mnemonic = tool.adapter_mnemonic,
        adapter_progress_message = tool.adapter_progress_message,
        memory = _memory(tool),
    )
    return struct(report = report, files = files, outputs = [report, files])

def _signoff_run(ctx, tool, info, drawn, pdk, stem, circuit_only):
    """The sign-off program's action, with today's output.

    `layout_signoff`'s of a layout's cells and circuit, or
    `circuit_signoff`'s of a circuit alone, writing `<stem>report.binpb`, of
    the tool's configuration, its one file, the sign-off tool's filled
    (`signoff_tool` of ledare/toolbox/signoff/tools.bzl), which the program
    reads in place of the catalogue filled (proposals/done/pdk_packages.md,
    "Step 2's toolbox split", 2.17).
    """
    pdk_info = drawn.pdk_info
    configs = tool.config.to_list()
    report = ctx.actions.declare_file(stem + "report.binpb")
    if len(configs) != 1 or not configs[0].basename.endswith(".binpb"):
        _fault(ctx, [report], "%s: %s reads one configuration, the sign-off tool's `SignoffToolConfig` filled (`signoff_tool` of ledare/toolbox/signoff/tools.bzl), a .binpb file, got %s" % (
            ctx.label,
            tool.label,
            ", ".join([f.basename for f in configs]) or "none",
        ))
        return struct(report = report, files = None, outputs = [report], faulted = True)
    config = configs[0]
    bins = [pdk_info.model_bins] if pdk_info.model_bins != None else []
    if circuit_only:
        single_cpu_action(
            ctx,
            runner = tool.program,
            args = [
                "circuit",
                "--circuit=" + drawn.circuit.path,
                "--pdk-manifest=" + pdk_info.manifest.path,
                "--config=" + config.path,
                "--report=" + report.path,
            ],
            inputs = [drawn.circuit, config, pdk_info.manifest, pdk_info.descriptor] + bins,
            outputs = [report],
            mnemonic = tool.circuit_mnemonic,
            progress_message = tool.circuit_progress_message,
            memory = _memory(tool),
        )
        return struct(report = report, files = None, outputs = [report])

    # What the fill left out of the blocks' fill, and the counts where the
    # layout's fill is mirrored across the middle, which the report lists.
    fill_removed = getattr(drawn, "fill_removed", None)
    removed = [fill_removed] if fill_removed else []
    fill_mirrored = getattr(drawn, "fill_mirrored", None)
    mirrored = [fill_mirrored] if fill_mirrored else []

    # Direct declared children: only when schematic declarations exist and at
    # least one declared child field has a tested layout cell on `pdk`, pass
    # `--declarations` and `--tested=<field>|<target>|<cells_binpb>` so
    # `signoff_program` can certify verified direct tested children without
    # unused generator/parameter inputs.
    child_args = []
    child_files = []
    decl = ctx.attr.schematic_circuit[LedareCircuitInfo].declarations if ctx.attr.schematic_circuit else None
    if decl and info.children:
        tested = []
        for field in sorted(info.children):
            child = info.children[field]
            tested_cells = child.cells.get(pdk)
            if tested_cells:
                tested.append((field, child.info.block, tested_cells))
        if tested:
            child_args.append("--declarations=" + decl.path)
            child_files.append(decl)
            for field, target, tested_cells in tested:
                child_args.append("--tested=%s|%s|%s" % (field, target, tested_cells.path))
                child_files.append(tested_cells)

    single_cpu_action(
        ctx,
        runner = tool.program,
        args = [
            "report",
            "--cells=" + drawn.cells.path,
            "--circuit=" + drawn.circuit.path,
            "--pdk-manifest=" + pdk_info.manifest.path,
            "--config=" + config.path,
            "--report=" + report.path,
        ] + ["--fill_removed=" + f.path for f in removed] + ["--fill_mirrored=" + f.path for f in mirrored] + child_args,
        inputs = [drawn.cells, drawn.circuit, config, pdk_info.manifest, pdk_info.descriptor] + bins + removed + mirrored + child_files,
        outputs = [report],
        mnemonic = tool.mnemonic,
        progress_message = tool.progress_message,
        memory = _memory(tool),
    )
    return struct(report = report, files = None, outputs = [report])

def _block_config(ctx, tool, info, pdk, pdk_info, family, stem):
    """The block's own configuration of `tool`, which its `block_filler` fills.

    `<stem>config.binpb`, of the run's own stem, beside its report: of the
    family's run whose report keeps today's paths
    `<prefix>_<family>_config.binpb`, and of any other run of the family
    `<target>/<key>/config.binpb`, so that two tools that read one family's
    readings, each filling its configuration, don't write one file. The
    tool's `config` filled from the estimates that the planning of the pool
    that the tool plans reads, its entry's, as the block takes them, which
    its extraction's file of them gives, then from the tool's own
    `estimates`, each in their names' order, as the electromigration check's
    answers file was compiled for each block before (proposals/done/pdk_packages.md,
    "Step 2's toolbox split", 2.16). Why not, in words, where the PDK lists no
    pool of the tool's kind.
    """
    pools = [pool for pool in pdk_info.pools if pool.kind == tool.plans_pool]
    if not pools:
        return "it plans the %s pool, which %s lists none of" % (tool.plans_pool, pdk_info.name)
    names = {name: True for name in pools[0].estimates}
    planned = [
        est.file
        for est in sorted(pdk_info.estimates, key = lambda est: est.name)
        if est.name in names
    ]
    estimates = [est.file for est in tool.estimates]
    config = tool.config.to_list()
    taken = info.estimates[pdk]["planned"]
    taken_files = [taken] if taken else []
    out = ctx.actions.declare_file(stem + "config.binpb")
    single_cpu_action(
        ctx,
        runner = tool.block_filler,
        args = ["--pdk=" + pdk_info.name] +
               ["--config=" + f.path for f in config] +
               ["--planned=" + f.path for f in planned] +
               ["--estimate=" + f.path for f in estimates] +
               ["--taken-estimates=" + f.path for f in taken_files] +
               ["--out=" + out.path],
        inputs = config + planned + estimates + taken_files,
        outputs = [out],
        mnemonic = "Ledare" + "".join([word.capitalize() for word in family.split("_")]) + "Config",
        progress_message = "Filling the %s check's configuration of %%{label} from what it takes of the PDK package's estimates" % family.replace("_", " "),
    )
    return out

def _pool_check_run(ctx, tool, family, info, found, pdk, stem):
    """A pool check's action, with `_pool_report`'s command line and output.

    Of the check that reads the readings of `family`, its tool's `readings`,
    writing `<stem>report.binpb`.
    """
    drawn = found.drawn
    pdk_info = info.pdks[pdk]
    report = ctx.actions.declare_file(stem + "report.binpb")
    done = struct(report = report, files = None, outputs = [report])

    def refuse(why):
        _fault(ctx, [report], "%s: %s, of %s: %s" % (ctx.label, family, tool.label, why))
        return struct(report = report, files = None, outputs = [report], faulted = True)

    if tool.reads_cells and not found.cells:
        return refuse("it reads the layout's cells, so it has no report of a circuit alone")
    cells = [found.cells] if tool.reads_cells else []
    if not ctx.attr.readings:
        return refuse("the target has no pool's readings")
    given = ctx.attr.readings[LedareReadingsInfo]
    readings = given.files.get(family)
    if not readings:
        return refuse("the pool's readings have no file of %s" % family)

    # The pools' answers, which every check of the pool reads but the one
    # that plans it, whose tool's `block_filler` fills its configuration for
    # each block (`_block_config`).
    pool_answers = []
    if not tool.plans_pool:
        pool_answers_files = ctx.attr.pool_answers[DefaultInfo].files.to_list() if ctx.attr.pool_answers else []
        if not pool_answers_files:
            return refuse("it reads the pool's programs' answers, which the target has none of")
        if len(pool_answers_files) != 1:
            return refuse("it reads the pool's programs' answers, which must be one .binpb file, got %d" % len(pool_answers_files))
        if not pool_answers_files[0].basename.endswith(".binpb"):
            return refuse("it reads the pool's programs' answers, which must be a .binpb file, got %s" % pool_answers_files[0].basename)
        pool_answers = [pool_answers_files[0]]

    # The check reads its compiled configuration files via `--config`, in
    # the tool's declared order; one whose tool fills it for each block, the
    # block's own (`_block_config`).
    if tool.block_filler:
        filled = _block_config(ctx, tool, info, pdk, pdk_info, family, stem)
        if type(filled) == "string":
            return refuse(filled)
        config_files = [filled]
    else:
        config_files = tool.config.to_list()

    # What the check reads of the block's spec and the pool, its readings,
    # in place of them, and, of a check whose readings hold the activities'
    # periods, the results directories whose plots they name, every stage's,
    # in the order that the readings action took them.
    # The sets that the simulator declares, by which the check refuses a
    # directory of another.
    named = []
    declared = []
    if tool.reads_periods:
        named += [("--simulation-results=" + name, result) for name, result in result_directories(given.results.pool)]
        declared.append(given.results.pool)
    if "channel" in tool.reads_pools:
        named += [("--channel-results=" + name, result) for name, result in result_directories(given.results.channels)]
        declared.append(given.results.channels)

    # The PDK's descriptor, which a Rust program is given, as it carries no
    # PDK's files.
    single_cpu_action(
        ctx,
        runner = tool.program,
        args = ["report"] + ["--cells=" + cell.path for cell in cells] + [
                   "--circuit=" + drawn.circuit.path,
                   "--pdk=" + pdk,
                   "--block=" + info.block,
                   "--descriptor=" + pdk_info.descriptor.path,
               ] + ["--pool-answers=" + f.path for f in pool_answers] +
               ["--config=" + f.path for f in config_files] + [
            "--readings=" + readings.path,
            "--report=" + report.path,
        ] + ["%s=%s" % (flag, result.path) for flag, result in named] + declared_sets(*declared),
        inputs = cells + [drawn.circuit, readings] + pool_answers + config_files +
                 [pdk_info.descriptor] + [result for _, result in named],
        outputs = [report],
        mnemonic = tool.mnemonic,
        progress_message = tool.progress_message,
        memory = _memory(tool),
    )
    return done

def _family(tool):
    """The report family of a run of `tool`: of a pool check, its readings.

    Of the tool alone, whatever keys the entries that name it have and in
    whatever order the list gives them.
    """
    if tool.shape == "drc":
        return "drc"
    if tool.shape == "signoff":
        return "signoff"
    return tool.readings

def _legacy(family, groups):
    """Of the list's runs of `family`, the one whose report keeps today's paths.

    The run that answers the family's own key (`drc`, or a pool check's), or
    else the one that answers most keys, then by its tool's label: chosen by
    what the runs are, never by the list's order (decision 21), as the
    family's readers read that run's report under today's names.
    """
    return sorted(
        groups,
        key = lambda group: (family not in group.keys, -len(group.keys), str(group.tool.label)),
    )[0]

def signoff_runs(pdk_info, circuit_only):
    """The runs of a PDK's list, as a block's sign-off reports declare them.

    The list's entries, each a key's status and words, and the tools that
    they name, grouped by tool target in the list's order, one run of each
    (decision 21), each with its report family and whether it is the
    family's run whose report keeps today's names (`_legacy`). A function of
    the list alone, so that a sweep's entry of the PDK states what each of
    its variants' sign-off reports runs without reading one.

    Args:
      pdk_info: The PDK's PdkInfo.
      circuit_only: Whether the runs are of a circuit alone, of a target
        without a layout, which a tool runs only where it and
        the entry have a circuit's mode.

    Returns:
      A struct of `entries`, a dict from each key of the list, in its
      order, to a struct of `status` ("run", "unimplemented", "spec_held"
      or "not_run"), `title`, `reason` and `tool` (the PdkCheckToolInfo of
      a key that a run answers, else None); and `groups`, the runs, in the
      list's order, each a struct of `tool`, `keys`, `family`, `legacy` and
      `report`, the report's path after the target's prefix, `<prefix>`,
      of a target named `<prefix>_signoff_reports` (of a circuit alone,
      `<prefix>_circuit_signoff_reports`), as `_signoff_reports_impl` names
      it.
    """
    entries = {}
    grouped = {}
    for entry in pdk_info.checks:
        if entry.kind != "tool":
            entries[entry.key] = struct(status = entry.kind, title = entry.title, reason = entry.unimplemented_reason, tool = None)
            continue
        tool = entry.tool
        if circuit_only and not (tool.circuit_mode and entry.circuit_mode):
            entries[entry.key] = struct(status = "not_run", title = entry.title, reason = "it reads a layout, which a circuit alone has none of", tool = None)
            continue
        group = grouped.get(tool.label)
        if group == None:
            group = struct(tool = tool, keys = [])
            grouped[tool.label] = group
        group.keys.append(entry.key)
        entries[entry.key] = struct(status = "run", title = entry.title, reason = "", tool = tool)

    # Of each family, the run whose report keeps today's paths
    # (`_legacy`).
    by_family = {}
    for group in grouped.values():
        by_family.setdefault(_family(group.tool), []).append(group)
    legacy_runs = {family: _legacy(family, groups).tool.label for family, groups in by_family.items()}
    groups = []
    for group in grouped.values():
        family = _family(group.tool)
        legacy = legacy_runs[family] == group.tool.label
        if legacy:
            stem = "_circuit_signoff_" if family == "signoff" and circuit_only else "_" + family + "_"
        else:
            stem = ("_circuit_signoff_reports/" if circuit_only else "_signoff_reports/") + sorted(group.keys)[0] + "/"
        groups.append(struct(
            tool = group.tool,
            keys = group.keys,
            family = family,
            legacy = legacy,
            report = stem + "report.binpb",
        ))
    return struct(entries = entries, groups = groups)

def _signoff_reports_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    found = drawn_or_circuit(ctx.label, info, ctx.attr.layout, ctx.attr.circuit)
    pdk = found.pdk
    check_process(info, pdk)
    pdk_info = info.pdks[pdk]
    circuit_only = ctx.attr.circuit != None
    prefix = ctx.attr.prefix
    listed = signoff_runs(pdk_info, circuit_only)
    entries = {
        key: struct(status = entry.status, title = entry.title, reason = entry.reason, run = None)
        for key, entry in listed.entries.items()
    }

    runs = []
    families = {}

    def declare(tool, keys, family, stem):
        if _memory(tool) not in (512, 1024):
            made = _faulted_run(ctx, tool, keys, family, stem, "it reserves %d MB, where an action reserves 512 or 1024" % tool.memory_mb)
        elif tool.shape == "drc":
            made = _drc_run(ctx, tool, found.drawn, stem)
        elif tool.shape == "signoff":
            made = _signoff_run(ctx, tool, info, found.drawn, pdk, stem, circuit_only)
        else:
            made = _pool_check_run(ctx, tool, family, info, found, pdk, stem)
        run = struct(
            tool = tool.label,
            shape = tool.shape,
            keys = keys,
            family = family,
            report = made.report,
            files = made.files,
            decks = tool.decks.decks if tool.decks else None,
            outputs = made.outputs,
            config = tool.config,
            faulted = getattr(made, "faulted", False),
        )
        runs.append(run)
        return run

    # Of each family, the run whose report keeps today's paths,
    # `<prefix>_<family>_...`, which today's readers read (`_legacy`); any
    # other run of the family writes in a directory of its own under the
    # target's, named by the lowest of its keys, `<target>/<key>/report.binpb`
    # (and of DRC `files`, `report_run.binpb` and `report_run_files`): the
    # list's keys are unique and of `[a-z][a-z0-9_]*`, so no two runs' paths
    # meet, and the list's order changes none of them.
    def legacy_stem(family):
        if family == "signoff" and circuit_only:
            return prefix + "_circuit_signoff_"
        return prefix + "_" + family + "_"

    for group in listed.groups:
        stem = legacy_stem(group.family) if group.legacy else "%s/%s/" % (ctx.label.name, sorted(group.keys)[0])
        run = declare(group.tool, group.keys, group.family, stem)
        if group.legacy:
            families[group.family] = run
        for key in group.keys:
            entries[key] = struct(status = "run", title = entries[key].title, reason = "", run = run)

    outputs = depset([output for run in runs for output in run.outputs])
    groups = {
        key: depset(entry.run.outputs)
        for key, entry in entries.items()
        if entry.run
    }
    return [
        DefaultInfo(files = outputs, runfiles = ctx.runfiles(transitive_files = outputs)),
        OutputGroupInfo(**groups),
        LedareSignoffReportsInfo(
            circuit_only = circuit_only,
            entries = entries,
            families = families,
            pdk = pdk,
            runs = runs,
        ),
    ]

# A block's sign-off reports on a PDK, `<block>_<pdk>_signoff_reports`, or of
# a target without a layout `<target>_<pdk>_circuit_signoff_reports`:
# an action, or a few, of each run of a tool that the PDK's list names, each
# writing its report whether or not the block passes, without what the block
# lists, which the tests read. An output group of each key of the list that
# a run answers, named by the key, holds that run's report; the default
# outputs are every run's. Of a circuit alone, the runs of the tools that
# have a circuit's mode, for the entries that the list answers so.
signoff_reports = rule(
    implementation = _signoff_reports_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The block's `name_<pdk>_schematic_circuit`, in the place of
        # `layout`, of a target without a layout.
        "circuit": attr.label(providers = [LedareCircuitInfo]),
        # The block's `name_<pdk>_layout`, or with `circuit` none.
        "layout": attr.label(providers = [LedareLayoutInfo]),
        # The PDK's answers file of the pool's programs, the block's own,
        # which every pool check but the one that plans the pool reads. Uses
        # `allow_files = True` so both a direct source `.binpb` file and an
        # empty `_planned_answers` target (when no layout pool is listed)
        # analyse cleanly; the pool-check path enforces exactly one `.binpb`
        # file.
        "pool_answers": attr.label(allow_files = True),
        # The prefix of the files that its runs write, `<block>_<pdk>`, as
        # today's per-check targets named them.
        "prefix": attr.string(mandatory = True),
        # The pools' readings, `name_<pdk>_electromigration_readings`.
        "readings": attr.label(providers = [LedareReadingsInfo]),
        # The block's `name_<pdk>_schematic_circuit`, whose declarations
        # (`name_<pdk>_declarations.binpb`) the sign-off program reads for a
        # block that places children.
        "schematic_circuit": attr.label(providers = [LedareCircuitInfo]),
    },
)

def _signoff_report_impl(ctx):
    run = ctx.attr.reports[LedareSignoffReportsInfo].families.get(ctx.attr.family)
    if not run:
        fail("%s: %s has no run of %s" % (ctx.label, ctx.attr.reports.label, ctx.attr.family))
    return [DefaultInfo(
        files = depset([run.report]),
        runfiles = ctx.runfiles(files = run.outputs),
    )]

# The report of one of today's report families (`family`: `drc`, `signoff` or
# a pool check's key) of a block's sign-off reports (`reports`), alone, with
# its other outputs (DRC's directory) in its runfiles: for a test that reads
# one report by its path, as `$(rlocationpath)` names one file.
signoff_report = rule(
    implementation = _signoff_report_impl,
    attrs = {
        "family": attr.string(mandatory = True),
        "reports": attr.label(mandatory = True, providers = [LedareSignoffReportsInfo]),
    },
)
