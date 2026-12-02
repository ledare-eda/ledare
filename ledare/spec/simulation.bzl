# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Shared solver sessions with dynamic request counts and bounded stage depth.

A spec check's pool is planned by the runner (ledare/spec/runner), on the
block under test that its `dut` program writes, under the check's name,
`<check>_simulations`; a sign-off check's, by its own Rust planner, on the
stages that every sign-off pool shares (ledare/signoff/measure/prepared.rs);
each with one layout of directories, so that
a request that two plan is one solver action (decisions/specs.md, "The
runner's pool is the Python pool's rounds, ...").
"""

load("//ledare:block_info.bzl", "LedareBlockInfo", "check_process")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:single_cpu.bzl", "SINGLE_CPU_ENV", "single_cpu_action")
load("//ledare/layout:layout.bzl", "LedareCircuitInfo", "LedareExtractionInfo", "LedareLayoutInfo", "extracted_netlist", "layout_process")
load("//ledare/spec/stale_results:stale_results.bzl", "STALE_RESULTS_ATTR", "STALE_RESULTS_EXEC_GROUPS", "stale_results_removed")

visibility(INTERNAL)

SimulationsInfo = provider(
    doc = """A pool's simulations, as the test that reads them names them:
known at analysis time, so the number of stages isn't needed when BUILD
files load.""",
    fields = {
        "manifest": """The File of the last planning round's merged plan,
which binds every result to its measurement (the runner's
`--simulation-manifest`).""",
        "mismatch_results": """The directories of the results of each
stage's sessions that simulate with the models that deal mismatch by device,
a list of Files in the order of the stages (the runner's
`--simulation-mismatch-results`).""",
        "results": """The directories of the results of each stage's other
sessions, a list of Files in the order of the stages (the runner's
`--simulation-results`): of a session that simulates several requests
(ledare/spec/merge/lib.rs), the session's, which the plans name.""",
    },
)

RunnerPoolInfo = provider(
    doc = """What a spec check of data's pool gives its reports, beside its
SimulationsInfo: what the block's Python wrote of it and each call's
extraction.""",
    fields = {
        "block_under_test": """The File of what the block's Python wrote of
it, a binary `BlockUnderTest` (ledare/spec/dut).""",
        "extracted": """The File of every call's extraction, a binary
`Responses`, by its id.""",
        "first": """The first round's calls, each type's File of binary
`Requests` by its name, which a spec view's show calls read
(ledare/view/spec/figure_requests.rs).""",
        "first_inputs": """The first round's compile inputs, each type's File of
binary `CompileInputs` by its name, holding the PDK, full fixtures and per-call
conditions, which the deck compiler, decoder and spec view read.""",
        "plans": """Each simulated stage's plan files (list of lists of Files,
indexed by 0-based stage), which a spec view's show calls read for each
simulation's probes when decoding results.""",
    },
)

SignoffFixtureInfo = provider(
    doc = """A sign-off check's test fixture, which the sign-off pools' rules
plan and simulate in a block's place (`fixture`): a circuit that a test's
Python builds, not a block, with its spec of data's hooks, its parameters and
its use's requirements on a process, as a block's actions are given them
(`signoff_block_files`), and, of the symmetry check's, its extracted netlist
and what it takes of Ledare's estimates of a mismatch
(ledare/signoff/fixture_pools.bzl).""",
    fields = {
        "block": """The target that the programs name it by (`--block`), a
string, as a block's label names it.""",
        "circuit": "The File of its circuit, a binary `Package`.",
        "extracted": """The File of its extracted netlist, or None of a
fixture of no symmetry check.""",
        "parameters": "The File of its parameters on the process.",
        "pdk": "Its process's name.",
        "requirements": "The File of its use's requirements on the process.",
        "spec": "The File of its spec of data's hooks, a binary `DataSpec`.",
        "taken_estimates": """The File of what it takes of Ledare's estimates
of a mismatch (ledare/taken_estimates.py), or None of a fixture of no
symmetry check.""",
    },
)

def signoff_fixture_files(fixture):
    """The files that the sign-off pools' programs are given of a fixture.

    Args:
      fixture: The fixture's SignoffFixtureInfo.

    Returns:
      A list of (flag, File) pairs, as of a block (`signoff_block_files`).
    """
    return [
        ("--circuit", fixture.circuit),
        ("--parameters-file", fixture.parameters),
        ("--spec-file", fixture.spec),
        ("--requirements-file", fixture.requirements),
    ]

def drawn_or_circuit(label, info, layout, circuit):
    """A block's layout, or of a sweep that draws none its circuit, and its process.

    A rule that reads the circuit that a block's layout drew reads, of a
    sweep's variant that draws no layout (`ledare_sweep`'s `layout = False`),
    the circuit from its schematic alone in its place
    (`LedareCircuitInfo`), whose `block`, `pdk` and `circuit` are the
    layout's fields of the same names. It fails, naming the rule's target
    `label`, unless exactly one of them is given, or if it is another
    block's.

    Args:
      label: The rule's label.
      info: The block's LedareBlockInfo.
      layout: The target of the block's `name_<pdk>_layout`, or None.
      circuit: The target of the block's `name_<pdk>_schematic_circuit`,
        or None.

    Returns:
      A struct of `drawn`, the LedareLayoutInfo or the LedareCircuitInfo,
      `cells`, the File of the layout's cells, None of a circuit, and
      `pdk`, its process.
    """
    if bool(layout) == bool(circuit):
        fail("%s: give the block's `layout`, or of a sweep that draws none its `circuit`, one of them" % label)
    drawn = layout[LedareLayoutInfo] if layout else circuit[LedareCircuitInfo]
    return struct(
        drawn = drawn,
        cells = drawn.cells if layout else None,
        pdk = layout_process(label, info, drawn),
    )

def _planned_of(ctx):
    """What a sign-off pool's rule plans, its block's or its fixture's.

    Exactly one of `block` with `layout`, a block's, `block` with
    `circuit`, where the rule has one, a block's circuit of a sweep that
    draws no layout, and `fixture`, a test's fixture's
    (`SignoffFixtureInfo`), is given; `max_conditions`, a fixture's alone.

    Args:
      ctx: The rule's context, with `block`, `layout`, `fixture` and
        `max_conditions`, and maybe `circuit`.

    Returns:
      A struct of `block`, the target that the programs name, `pdk`, its
      process, `files`, the (flag, File) pairs of what they are given of it
      (`signoff_block_files`), `args`, the planner's arguments that bound
      it, `--max-conditions` of a fixture that sets it, and, of a block,
      `info` and `layout`, its LedareBlockInfo and LedareLayoutInfo, or its
      LedareCircuitInfo, None of a fixture.
    """
    circuit = getattr(ctx.attr, "circuit", None)
    if ctx.attr.fixture:
        if ctx.attr.block or ctx.attr.layout or circuit:
            fail("%s: give a block's `block` and `layout`, or a fixture's `fixture`, not both" % ctx.label)
        if ctx.attr.max_conditions < 0:
            fail("%s: max_conditions must be positive, or 0 for every condition" % ctx.label)
        found = ctx.attr.fixture[SignoffFixtureInfo]
        return struct(
            block = found.block,
            pdk = found.pdk,
            files = signoff_fixture_files(found),
            args = ["--max-conditions=%d" % ctx.attr.max_conditions] if ctx.attr.max_conditions else [],
            info = None,
            layout = None,
            fixture = found,
        )
    if not (ctx.attr.block and (ctx.attr.layout or circuit)):
        fail("%s: give a block's `block` and `layout`, or a fixture's `fixture`" % ctx.label)
    if ctx.attr.max_conditions:
        fail("%s: max_conditions is a fixture's alone, as a block's readings read every condition" % ctx.label)
    info = ctx.attr.block[LedareBlockInfo]
    found = drawn_or_circuit(ctx.label, info, ctx.attr.layout, circuit)
    return struct(
        block = info.block,
        pdk = found.pdk,
        files = signoff_block_files(info, found.drawn, found.pdk),
        args = [],
        info = info,
        layout = found.drawn,
        fixture = None,
    )

# What a sign-off pool's rule plans, a block's (`block`, `layout`) or a
# test's fixture's (`fixture`), and how many of its use's conditions
# (`_planned_of`).
_PLANNED_ATTRS = {
    # The block's `name` (`name_library` for an unfinished block, or for one
    # without a spec), whose LedareBlockInfo says what to plan; none of a
    # fixture.
    "block": attr.label(providers = [LedareBlockInfo]),
    # A sign-off check's test fixture, planned in a block's place
    # (ledare/signoff/fixture_pools.bzl); none of a block.
    "fixture": attr.label(providers = [SignoffFixtureInfo]),
    # The block's `name_<pdk>_layout`; none of a fixture.
    "layout": attr.label(providers = [LedareLayoutInfo]),
    # The planner's `--max-conditions`, a fixture's alone: the first that
    # many of its use's conditions, every one where 0, as its readings
    # are given it too.
    "max_conditions": attr.int(default = 0),
}

def simulation_schedule(stages = 1):
    """Allocate workflow depth; each stage plans in one action, and each solve uses one CPU.

    Args:
      stages: Maximum number of result-dependent simulation stages.

    Returns:
      Scheduling options for ledare_block's shared simulation pools.
    """
    if type(stages) != "int" or stages < 1:
        fail("simulation_schedule.stages must be a positive integer")
    return struct(stages = stages)

def spec_cells(label, info, pdk, layout, without_cells = False):
    """The cells that a spec check of a block on `pdk` reads, or None.

    A block with a layout generator has a layout action on each process,
    `name_<pdk>_layout`, whose cells its spec checks and their planning read
    (the runner's `--cells`), for the layout's area and its fingers' places,
    rather than drawing the layout again; so a layout that can't be drawn
    fails them to build (decisions/specs.md, "Area, power and delay"). It
    fails, naming the rule's target `label`, if the block has a layout
    generator and `layout` is None, or if `layout` is another block's or
    on another process. A check that plans `without_cells`, a sweep's
    variant's before layout that draws none (`ledare_sweep`'s
    `layout = False`), reads none, and a test of it that reads the layout
    gets the runner's error for that in its report.

    Args:
      label: The rule's label.
      info: The block's LedareBlockInfo.
      pdk: The process.
      layout: The target of the block's `name_<pdk>_layout`, which returns
        its LedareLayoutInfo, or None for a block without a layout, or for
        a check `without_cells`.
      without_cells: Whether the check plans without the layout's cells.

    Returns:
      The File of the layout's cells, or None.
    """
    if without_cells:
        if layout:
            fail("%s: a check without cells reads no layout, but `layout` is %s" % (label, layout.label))
        return None
    if not layout:
        if info.layout:
            fail("%s: %s has a layout generator, so its spec check reads the cells that its layout action draws, `layout`" % (label, info.block))
        return None
    drawn = layout[LedareLayoutInfo]
    process = layout_process(label, info, drawn)
    if process != pdk:
        fail("%s: the layout is %s's on %s, not on %s" % (label, info.block, process, pdk))
    return drawn.cells

def file_arguments(pairs, path = None):
    """The arguments of `pairs`, and their Files.

    Args:
      pairs: (flag, File) pairs, in order.
      path: The function that gives a File's path as the program finds it,
        or None for its path in the execution root, as an action's.

    Returns:
      A struct of `args`, `<flag>=<path>` of each pair in order, and
      `files`, their Files.
    """
    return struct(
        args = [flag + "=" + (path(found) if path else found.path) for flag, found in pairs],
        files = [found for _, found in pairs],
    )

def signoff_block_files(info, layout, pdk, spec_file = None):
    """The block's files that every planner and reader of its sign-off pools takes.

    Sign-off's programs build no block: they read the circuit that its layout
    drew (`--circuit`), its parameters on the process (`--parameters-file`)
    and, of a block with a spec, its spec (`--spec-file`), whose hooks they
    build with the runner's crate `spec_fixtures`, and its use's
    requirements (`--requirements-file`), each a file of the block's
    LedareBlockInfo or its layout's LedareLayoutInfo, by which they bind the
    pools that they plan and read (identity.proto's `PoolIdentity`).

    Args:
      info: The block's LedareBlockInfo.
      layout: The layout's LedareLayoutInfo, or of a sweep that draws no
        layout the LedareCircuitInfo of its circuit (`drawn_or_circuit`).
      pdk: The process.
      spec_file: The File of the spec that the programs take, the block's
        spec of data's hooks' bundle (`info.spec_file`) where None, as the
        pools' actions take it.

    Returns:
      A list of (flag, File) pairs, in that order.
    """
    found = [("--circuit", layout.circuit), ("--parameters-file", info.parameters_files[pdk])]
    if info.spec:
        found += [
            ("--spec-file", spec_file or info.spec_file),
            ("--requirements-file", info.requirements_files[pdk]),
        ]
    return found

# The PDK's files that sign-off's Rust programs are given, as they carry no
# PDK's files (`signoff_pdk_files`), which a rule that runs one has.
SIGNOFF_PDK_ATTRS = {
    # The PDK's descriptor, compiled, `//ledare/pdk:<pdk>_descriptor_binpb`.
    "descriptor": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    # The coefficients of the PDK's estimates of each finger's stress,
    # `//ledare/pdk:<pdk>_<estimate>_coefficients_binpb`, in their names'
    # order, against which a program holds what each session read back of
    # what ngspice simulated: none on a PDK without such an estimate.
    "stress": attr.label_list(allow_files = [".binpb"]),
}

def signoff_pdk_files(ctx):
    """The PDK's files that a sign-off program is given, of `SIGNOFF_PDK_ATTRS`.

    Args:
      ctx: The rule's context, with `SIGNOFF_PDK_ATTRS`.

    Returns:
      A list of (flag, File) pairs: its descriptor (`--descriptor`), then
      each of its coefficients (`--stress-coefficients`).
    """
    return [("--descriptor", ctx.file.descriptor)] + [
        ("--stress-coefficients", found)
        for found in ctx.files.stress
    ]

def pool_reading_files(found, kind = "simulation", mismatch = True):
    """What a reader of a sign-off pool is given of it, and the Files.

    Args:
      found: The pool's SimulationsInfo.
      kind: The flags' kind, `simulation` of the pool that a reader reads
        first, `channel` of the hot carrier check's pool of channels.
      mismatch: Whether to give the results of the sessions with the models
        that deal mismatch too, which a pool of channels has none of.

    Returns:
      A struct of `args` and `files` (`file_arguments`): its last stage's
      merged plan (`--<kind>-manifest`), each stage's results
      (`--<kind>-results`) and, with `mismatch`, its sessions' with the
      models that deal mismatch (`--<kind>-mismatch-results`).
    """
    return file_arguments(
        [("--%s-manifest" % kind, found.manifest)] +
        [("--%s-results" % kind, result) for result in found.results] +
        ([("--%s-mismatch-results" % kind, result) for result in found.mismatch_results] if mismatch else []),
    )

def pool_readings_arguments(block, pdk, files, simulations, readings, channels = None, extra = None):
    """The arguments and inputs of a pool's readings' action.

    What the readings' program (//ledare/signoff:pool_readings_rust) is
    given, of a block's pools (`_pool_readings` in ledare/ledare.bzl) and of
    a test's fixture's (ledare/signoff/fixture_pools.bzl) alike, so that the
    two can't drift apart.

    Args:
      block: The target that the program names, `--block`.
      pdk: The process, `--pdk`.
      files: (flag, File) pairs of what the pools were planned of, by which
        the program binds them (`PoolIdentity`): the PDK's files, the
        block's or the fixture's, a parent's declarations, the pool's
        answers.
      simulations: The electromigration check's pool's SimulationsInfo.
      readings: The File of each check's readings, by check, in order.
      channels: The hot carrier check's pool of channels' SimulationsInfo,
        or None.
      extra: A struct of further `args` and their `files`, after `files`':
        a parent's children (`--child`), or a fixture's
        `--max-conditions`; or None.

    Returns:
      A struct of `args`, the program's arguments, and `inputs`, its Files.
    """
    given = file_arguments(files)
    pools = [pool_reading_files(simulations)]
    if channels:
        pools.append(pool_reading_files(channels, "channel", mismatch = False))
    extra_args = extra.args if extra else []
    extra_files = extra.files if extra else []
    return struct(
        args = [
            "--block=" + block,
            "--pdk=" + pdk,
        ] + given.args + extra_args + [arg for pool in pools for arg in pool.args] + [
            "--readings=%s=%s" % (check, found.path)
            for check, found in readings.items()
        ],
        inputs = given.files + extra_files + [found for pool in pools for found in pool.files],
    )

def _resources(_os, _inputs):
    return {"cpu": 1, "memory": 512}

# A solver action runs the kernel alone, a Rust program
# (ledare/sim/solver): a change to anything in its key (the kernel's
# closure, which //ledare/sim:kernel_closure_test pins) reruns every
# simulation. It gives the kernel no deadline.
def _solve(template_ctx, *, input_directories, output_directories, tools, additional_inputs, additional_params):
    for request in input_directories["requests"].children:
        output = template_ctx.declare_file(request.basename, directory = output_directories["results"])
        template_ctx.run(
            executable = tools["kernel"],
            inputs = depset([request], transitive = [additional_inputs["models"]]),
            outputs = [output],
            arguments = [
                "--request=" + request.path,
                "--output=" + output.path,
                "--model-root=" + additional_params["model_root"],
            ],
            progress_message = "Simulating %{label}: " + request.basename,
        )

def merged_stage(ctx, stage, manifest, requests):
    """A pool's stage's merge (ledare/spec/merge, `LedareMerge`).

    Args:
      ctx: The pool's rule's context, with `_merge`.
      stage: The stage's number, from 0.
      manifest: The File of the stage's plan.
      requests: The directory of the stage's requests.

    Returns:
      The merged plan, `<name>/stage_<stage>.binpb`, and the directories of
      the requests of its sessions, `<name>/requests_<stage>`, and of those
      that simulate with the copy of the models that deals mismatch by
      device, `<name>/mismatch_requests_<stage>`, which the plans name
      (`PreparedSession.mismatch_models`), so that the other requests'
      solver actions don't depend on it.
    """
    merged = ctx.actions.declare_file(ctx.label.name + "/stage_%d.binpb" % stage)
    unique = ctx.actions.declare_directory(ctx.label.name + "/requests_%d" % stage)
    dealt = ctx.actions.declare_directory(ctx.label.name + "/mismatch_requests_%d" % stage)
    single_cpu_action(
        ctx,
        runner = ctx.attr._merge[DefaultInfo].files_to_run,
        args = ["--manifest=" + manifest.path, "--requests=" + requests.path, "--output=" + merged.path, "--requests-output=" + unique.path, "--mismatch-requests-output=" + dealt.path],
        inputs = [manifest, requests],
        outputs = [merged, unique, dealt],
        mnemonic = "LedareMerge",
    )
    return merged, unique, dealt

def solved(ctx, requests, models, name):
    """A solver action of each session of a stage (`LedareSimulate`).

    The kernel runs each with `models`.

    Args:
      ctx: The pool's rule's context, with `_kernel`.
      requests: The directory of the sessions' requests.
      models: The File of the copy of the PDK's models.
      name: The directory of the results, in the rule's own,
        `results_<stage>` or `mismatch_results_<stage>`.

    Returns:
      The directory of the results, each named as its request.
    """
    result = ctx.actions.declare_directory(ctx.label.name + "/" + name)
    ctx.actions.map_directory(
        input_directories = {"requests": requests},
        output_directories = {"results": result},
        tools = {"kernel": ctx.attr._kernel[DefaultInfo].files_to_run},
        additional_inputs = {"models": depset([models])},
        additional_params = {"model_root": models.path},
        env = SINGLE_CPU_ENV,
        resource_set = _resources,
        mnemonic = "LedareSimulate",
        implementation = _solve,
    )
    return result

def _pool(ctx, *, runner, args, files, schedule):
    """Plans and simulates a pool's stages; returns the pool's providers.

    Args:
      ctx: The rule's context, with the attributes that both pools have:
        `models`, `mismatch_models` and the private tools.
      runner: The planner's FilesToRunProvider.
      args: The planner's first arguments, which say what it plans.
      files: A list of (flag, File) pairs, the planner's inputs, each passed
        as `<flag>=<path>`, in order: the PDK's and the block's
        (`signoff_pdk_files`, `signoff_block_files`) and the check's own.
      schedule: A `simulation_schedule(...)` struct.
    """
    previous = None
    results = []
    mismatch_results = []
    stage_manifests = []
    request_dirs = []
    mismatch_request_dirs = []
    stale_results = []

    # The last planning round consumes final results and requires Done; it
    # may not create a fifth simulation in a four-stage pool.
    for stage in range(schedule.stages + 1):
        # One planning action a stage, whose time is almost all its start
        # (decisions/netlists_and_simulation.md, "A stage of a pool plans
        # in one action: ...").
        prefix = ctx.label.name + "/stage_%d_plan" % stage
        manifest = ctx.actions.declare_file(prefix + ".binpb")
        request_dir = ctx.actions.declare_directory(prefix + "_requests")
        planning = list(args) + [
            "--simulation-plan-out=" + manifest.path,
            "--simulation-requests-out=" + request_dir.path,
            "--simulation-stages=" + str(schedule.stages),
        ] + [
            flag + "=" + file.path
            for flag, file in files
        ]
        inputs = [file for _, file in files] + results + mismatch_results
        inputs.extend(stale_results)
        if previous:
            planning.append("--simulation-previous=" + previous.path)
            inputs.append(previous)
        planning += ["--simulation-results=" + result.path for result in results]
        planning += ["--simulation-mismatch-results=" + result.path for result in mismatch_results]
        if stage == schedule.stages:
            planning.append("--simulation-final")

        # The planning tool, which copies a round whose previous plan has
        # every invocation complete and runs the planner, a tool of the
        # action, in every other (decisions/netlists_and_simulation.md, "A
        # planning round whose previous plan has every invocation complete
        # is copied by a Rust program, ...").
        single_cpu_action(
            ctx,
            runner = ctx.attr._plan[DefaultInfo].files_to_run,
            args = [runner.executable.path] + planning,
            inputs = inputs,
            outputs = [manifest, request_dir],
            tools = [runner],
            mnemonic = "LedarePlan",
        )
        merged, unique, dealt = merged_stage(ctx, stage, manifest, request_dir)
        stage_manifests.append(merged)
        request_dirs.append(unique)
        mismatch_request_dirs.append(dealt)
        previous = merged
        if stage < schedule.stages:
            results.append(solved(ctx, unique, ctx.file.models, "results_%d" % stage))
            mismatch_results.append(
                solved(ctx, dealt, ctx.file.mismatch_models, "mismatch_results_%d" % stage),
            )
            stale_results.extend(stale_results_removed(ctx, [unique, dealt], [results[-1], mismatch_results[-1]]))
    return [
        DefaultInfo(files = depset([previous] + results + mismatch_results)),
        OutputGroupInfo(gate_artifacts = depset(stage_manifests + request_dirs + mismatch_request_dirs)),
        SimulationsInfo(manifest = previous, results = results, mismatch_results = mismatch_results),
    ]

# What both pools have: Ledare's copies of the PDK's models, which other
# sessions and Monte Carlo samples simulate with (ledare/pdk/models.py,
# each a directory laid out as the PDK's root), and the tools that plan,
# merge plans and simulate. The merge tool (ledare/spec/merge) and the
# kernel (ledare/sim/solver) are Rust, so a `LedareMerge` or
# `LedareSimulate` action runs no Python and its sandbox links no
# interpreter's runfiles (decisions/netlists_and_simulation.md, "Merging is
# a Rust program, ..." and "A solver action runs the kernel alone, ..."),
# and so is the planning tool, which runs the planner only where a round
# has work to plan. The runner's pool has them too (ledare/spec/runner).
POOL_ATTRS = {
    "mismatch_models": attr.label(allow_single_file = True, mandatory = True),
    "models": attr.label(allow_single_file = True, mandatory = True),
    "_kernel": attr.label(default = "//ledare/sim/solver:kernel", executable = True, cfg = "exec"),
    "_merge": attr.label(default = "//ledare/spec/merge:preparation_merge", executable = True, cfg = "exec"),
    "_plan": attr.label(default = "//ledare/spec/merge:preparation_plan", executable = True, cfg = "exec"),
    "_stale_results": STALE_RESULTS_ATTR,
}

def _answered(ctx, found, requests, path):
    """A type's program's responses to a round's calls.

    The answering tool writes them without starting the program where the
    file of calls is empty, a round's of a type that has no calls.

    Args:
      ctx: The pool's rule's context, with `_answer`.
      found: The type's LedareMeasurementInfo.
      requests: The File of its calls.
      path: The responses' path in the rule's outputs.

    Returns:
      The File of the responses.
    """
    answered = ctx.actions.declare_file(path)
    single_cpu_action(
        ctx,
        runner = ctx.attr._answer[DefaultInfo].files_to_run,
        args = [
            found.program.executable.path,
            "--requests=" + requests.path,
            "--responses=" + answered.path,
        ],
        inputs = [requests],
        outputs = [answered],
        tools = [found.program],
        mnemonic = "LedareMeasurementCalls",
        progress_message = "Calling %s for %%{label}" % found.name,
    )
    return answered

def _compiled(ctx, found, compile_inputs, plans, path, subset = False):
    """The deck compiler's responses to a type's round's plans.

    Compiles each planned simulation in `plans` from `compile_inputs`'s
    fixtures, PDK and per-call conditions into a `PlannedSimulation`, passing
    `done` and `error` responses through. The answering tool writes an empty
    responses file without starting the deck compiler where `plans` is empty.

    Args:
      ctx: The pool's rule's context, with `_answer`, `_compiler` and
        `cell_devices`.
      found: The type's LedareMeasurementInfo.
      compile_inputs: The File of the type's first round's `CompileInputs`.
      plans: The File of the type's program's plan responses for this round.
      path: The compiled responses' path in the rule's outputs.
      subset: Whether `plans` may hold a subset of `compile_inputs`'s calls
        (True for advance rounds after round 0; False for round 0's 1:1 join).

    Returns:
      The File of the compiled responses.
    """
    compiled = ctx.actions.declare_file(path)
    compiler = ctx.attr._compiler[DefaultInfo].files_to_run
    single_cpu_action(
        ctx,
        runner = ctx.attr._answer[DefaultInfo].files_to_run,
        args = [
            compiler.executable.path,
            "--inputs=" + compile_inputs.path,
            "--plans=" + plans.path,
            "--responses=" + compiled.path,
            "--read-back=show",
            "--cell-devices=" + ctx.file.cell_devices.path,
        ] + (["--subset"] if subset else []),
        inputs = [compile_inputs, plans, ctx.file.cell_devices],
        outputs = [compiled],
        tools = [compiler],
        mnemonic = "LedareMeasurementCompile",
        progress_message = "Compiling %s decks for %%{label}" % found.name,
    )
    return compiled

def _read_args(results, mismatch_results):
    """The runner's arguments that name a pool's results."""
    return ["--results=" + found.path for found in results] + [
        "--mismatch-results=" + found.path
        for found in mismatch_results
    ]

def runner_files(data):
    """The runner's arguments that name a spec of data's files, and them.

    Args:
      data: The block's LedareSpecDataInfo.

    Returns:
      A struct of `args`, the runner's arguments, and `inputs`, the Files.
    """
    return struct(
        args = [
            "--bench=" + data.bench.path,
            "--spec=" + data.spec.path,
            "--descriptors=" + data.descriptors.path,
            "--parameters-type=" + data.parameters_message,
            "--requirements-type=" + data.requirements_message,
        ],
        inputs = [data.bench, data.spec, data.descriptors] + [found.description for found in data.types],
    )

def spec_data_of(info):
    """The spec of data that a spec check's rule checks its block against.

    Args:
      info: The block's LedareBlockInfo.

    Returns:
      A struct of `data`, the LedareSpecDataInfo, and `process`, the module
      of the gradients that it assumes or None; or None where the block has
      no spec.
    """
    if info.spec_data:
        return struct(data = info.spec_data, process = info.process)
    return None

def _runner_pool(ctx, info, of_data, pdk, cells):
    """A spec check of data's pool, the runner's: its plan and rounds.

    What only Python builds of the block, written by the check's `dut`
    program, with what it takes of Ledare's estimates; each type's calls of
    the first round, `spec_runner plan`'s, answered by its program with its
    plans and compiled by the framework's deck compiler (`_compiler`,
    `LedareMeasurementCompile`); then each round's plan and requests,
    gathered by the runner through the planning tool, which copies a round
    whose previous plan is complete, merged and simulated as a sign-off
    check's pool's, under the same paths, and a search's advances between;
    and each call's extraction from its last stage's results.

    Args:
      ctx: The rule's context, with `dut`, `cell_devices`, `_runner`,
        `_compiler` and `_answer`.
      info: The block's LedareBlockInfo.
      of_data: The spec of data that it checks the block against, and the
        module of its gradients (`spec_data_of`).
      pdk: The process.
      cells: The File of the layout's cells, or None.

    Returns:
      The pool's providers: SimulationsInfo, and RunnerPoolInfo for its
      reports.
    """
    data = of_data.data
    runner = ctx.attr._runner[DefaultInfo].files_to_run
    files = [
        (flag, file)
        for flag, file in (("--cells", cells), ("--extracted", ctx.file.extracted), ("--lvs", ctx.file.lvs))
        if file
    ]
    parameters_file = info.parameters_files[pdk]
    requirements_file = info.requirements_files[pdk]

    # What the block takes of Ledare's estimates of a mismatch, which its
    # samples deal, and of a finger's stress, which its extracted fingers
    # take: its extraction's files of them, the names and the figures alone,
    # which every block has, empty where it takes none.
    taken = [info.estimates[pdk][kind] for kind in ("mismatch", "stress")]
    block = ctx.actions.declare_file(ctx.label.name + "/block_under_test.binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr.dut[DefaultInfo].files_to_run,
        args = [
            "--generator=" + info.generator.path,
            "--pdk=" + pdk,
            "--block=" + info.block,
            "--parameters-file=" + parameters_file.path,
            "--requirements-file=" + requirements_file.path,
            "--requirements-type=" + data.requirements_message,
            "--descriptors=" + data.descriptors.path,
        ] + [flag + "=" + file.path for flag, file in files] + [
            "--taken-estimates=" + found.path
            for found in taken
        ] + (["--process=" + of_data.process] if of_data.process else []) + ["--out=" + block.path],
        inputs = [info.generator, parameters_file, requirements_file, data.descriptors] + [file for _, file in files] + taken,
        outputs = [block],
        mnemonic = "LedareBlockUnderTest",
        progress_message = "Building the block under test of %{label}",
    )
    types = data.types
    named = runner_files(data)
    requests = {
        found.name: ctx.actions.declare_file("%s/first/%s_requests.binpb" % (ctx.label.name, found.name))
        for found in types
    }
    compile_inputs = {
        found.name: ctx.actions.declare_file("%s/first/%s_compile_inputs.binpb" % (ctx.label.name, found.name))
        for found in types
    }

    # A spec that measures nothing, whose bench instantiates no type, plans
    # no call: its planning checks its files and writes a mark, which the
    # rounds take as their first round's, so that the check plans it.
    checked = None if types else ctx.actions.declare_file("%s/first/checked" % ctx.label.name)
    single_cpu_action(
        ctx,
        runner = runner,
        args = ["plan"] + named.args + [
            "--block=" + block.path,
            "--stages=%d" % info.simulations.stages,
        ] + ["--unsimulated=" + kind for kind in sorted(info.unsimulated)] + [
            "--type=%s=%s" % (found.name, found.description.path)
            for found in types
        ] + [
            "--requests=%s=%s" % (found.name, requests[found.name].path)
            for found in types
        ] + [
            "--inputs=%s=%s" % (found.name, compile_inputs[found.name].path)
            for found in types
        ] + (["--checked=" + checked.path] if checked else []),
        inputs = named.inputs + [block],
        outputs = requests.values() + compile_inputs.values() + ([checked] if checked else []),
        mnemonic = "LedareRunnerPlan",
        progress_message = "Planning %{label}",
    )
    first = (
        [requests[found.name] for found in types] +
        [compile_inputs[found.name] for found in types] +
        ([checked] if checked else [])
    )
    first_args = [
        "--first=%s=%s" % (found.name, requests[found.name].path)
        for found in types
    ] + [
        "--first-inputs=%s=%s" % (found.name, compile_inputs[found.name].path)
        for found in types
    ]
    results = []
    mismatch_results = []
    stage_manifests = []
    request_dirs = []
    mismatch_request_dirs = []
    stale_results = []
    stage_plans = []
    previous = None
    stages = info.simulations.stages
    for stage in range(stages + 1):
        if stage == 0:
            calls = requests
        else:
            # A search's advances of its last stage, of no type where the spec
            # measures nothing.
            calls = {
                found.name: ctx.actions.declare_file("%s/round_%d/%s_requests.binpb" % (ctx.label.name, stage, found.name))
                for found in types
            }
        if stage > 0 and calls:
            prev_plans = stage_plans[stage - 1]
            single_cpu_action(
                ctx,
                runner = runner,
                args = [
                    "advance",
                    "--previous=" + previous.path,
                    "--block=" + block.path,
                ] + first_args + [
                    "--plans=%d=%s" % (stage, file.path)
                    for file in prev_plans
                ] + _read_args(results, mismatch_results) + [
                    "--requests=%s=%s" % (name, file.path)
                    for name, file in calls.items()
                ],
                inputs = [previous, block] + first + prev_plans + results + mismatch_results + stale_results,
                outputs = calls.values(),
                mnemonic = "LedareRunnerAdvance",
                progress_message = "Advancing round %d of %%{label}" % stage,
            )
        plans = {
            found.name: _answered(
                ctx,
                found,
                calls[found.name],
                "%s/round_%d/%s_plans.binpb" % (ctx.label.name, stage, found.name),
            )
            for found in types
        }
        if stage < stages:
            stage_plans.append(plans.values())
        responses = {
            found.name: _compiled(
                ctx,
                found,
                compile_inputs[found.name],
                plans[found.name],
                "%s/round_%d/%s_responses.binpb" % (ctx.label.name, stage, found.name),
                subset = stage > 0,
            )
            for found in types
        }

        # The round's plan and requests, as a sign-off check's pool's
        # planning writes them, through the planning tool, which copies a round whose
        # previous plan is complete without starting the runner.
        prefix = ctx.label.name + "/stage_%d_plan" % stage
        manifest = ctx.actions.declare_file(prefix + ".binpb")
        request_dir = ctx.actions.declare_directory(prefix + "_requests")
        gathering = ["gather"] + first_args + [
            "--type=%s=%s" % (found.name, found.description.path)
            for found in types
        ] + [
            "--responses=%s=%s" % (name, file.path)
            for name, file in responses.items()
        ] + [
            "--simulation-plan-out=" + manifest.path,
            "--simulation-requests-out=" + request_dir.path,
        ]
        inputs = first + [found.description for found in types] + responses.values()
        if previous:
            gathering.append("--simulation-previous=" + previous.path)
            inputs.append(previous)
        if stage == stages:
            gathering.append("--simulation-final")
        inputs.extend(stale_results)
        single_cpu_action(
            ctx,
            runner = ctx.attr._plan[DefaultInfo].files_to_run,
            args = [runner.executable.path] + gathering,
            inputs = inputs,
            outputs = [manifest, request_dir],
            tools = [runner],
            mnemonic = "LedarePlan",
        )
        merged, unique, dealt = merged_stage(ctx, stage, manifest, request_dir)
        stage_manifests.append(merged)
        request_dirs.append(unique)
        mismatch_request_dirs.append(dealt)
        previous = merged
        if stage < stages:
            results.append(solved(ctx, unique, ctx.file.models, "results_%d" % stage))
            mismatch_results.append(
                solved(ctx, dealt, ctx.file.mismatch_models, "mismatch_results_%d" % stage),
            )
            stale_results.extend(stale_results_removed(ctx, [unique, dealt], [results[-1], mismatch_results[-1]]))

    # Each call's extraction from its last stage's results.
    extraction = {
        found.name: ctx.actions.declare_file("%s/extract/%s_requests.binpb" % (ctx.label.name, found.name))
        for found in types
    }
    refused = ctx.actions.declare_file(ctx.label.name + "/extract/refused.binpb")
    plan_args = [
        "--plans=%d=%s" % (s + 1, file.path)
        for s, files in enumerate(stage_plans)
        for file in files
    ]
    plan_files = [file for files in stage_plans for file in files]
    single_cpu_action(
        ctx,
        runner = runner,
        args = [
            "extract",
            "--plan=" + previous.path,
            "--block=" + block.path,
            "--refused=" + refused.path,
        ] + first_args + plan_args + _read_args(results, mismatch_results) + [
            "--requests=%s=%s" % (name, file.path)
            for name, file in extraction.items()
        ],
        inputs = [previous, block] + first + plan_files + results + mismatch_results,
        outputs = extraction.values() + [refused],
        mnemonic = "LedareRunnerExtract",
        progress_message = "Extracting %{label}",
    )
    answered = [
        _answered(ctx, found, extraction[found.name], "%s/extract/%s_responses.binpb" % (ctx.label.name, found.name))
        for found in types
    ]
    extracted = ctx.actions.declare_file(ctx.label.name + "/extracted.binpb")
    single_cpu_action(
        ctx,
        runner = runner,
        args = ["collect", "--out=" + extracted.path] + [
            "--responses=" + found.path
            for found in answered + [refused]
        ],
        inputs = answered + [refused],
        outputs = [extracted],
        mnemonic = "LedareRunnerCollect",
        progress_message = "Collecting the extractions of %{label}",
    )
    return [
        DefaultInfo(files = depset([previous] + results + mismatch_results)),
        OutputGroupInfo(gate_artifacts = depset(stage_manifests + request_dirs + mismatch_request_dirs)),
        SimulationsInfo(manifest = previous, results = results, mismatch_results = mismatch_results),
        RunnerPoolInfo(
            block_under_test = block,
            extracted = extracted,
            first = requests,
            first_inputs = compile_inputs,
            plans = stage_plans,
        ),
    ]

def _spec_simulations_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    cells = spec_cells(ctx.label, info, pdk, ctx.attr.layout, ctx.attr.without_cells)
    of_data = spec_data_of(info)
    if not of_data:
        fail("%s: %s has no spec, so it has no spec check" % (ctx.label, info.block))
    return _runner_pool(ctx, info, of_data, pdk, cells)

# The simulations of a spec check of `block` on `pdk`, before layout or,
# with `extracted` and `lvs`, after it, from the block's parameters and
# requirements on the process, with the block's schedule, all of which it
# reads from the block's LedareBlockInfo, and for a block with a layout,
# from the cells that its layout action drew, which it reads from the
# layout's LedareLayoutInfo: planned by the runner, on the block under test
# that `dut` writes, each type's calls answered by its program
# (`_runner_pool`).
spec_simulations = rule(
    implementation = _spec_simulations_impl,
    exec_groups = STALE_RESULTS_EXEC_GROUPS,
    attrs = dict(POOL_ATTRS, **{
        # The block's `name` (`name_library` for an unfinished
        # block, or for one without a spec), whose LedareBlockInfo
        # says what to plan.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The PDK's compiled file of the devices ngspice builds of each
        # subcircuit cell (`<pdk>_cell_devices.binpb`), read by the deck
        # compiler for Noise analyses.
        "cell_devices": attr.label(allow_single_file = [".binpb"], mandatory = True),
        # The program that writes what only Python builds of the block
        # (ledare/spec/dut/dut.py), which imports the block's code without
        # its layout's and the PDK's descriptor and Ledare's estimates on
        # it, which the macro makes beside the check. It isn't the
        # provider's: with it, every such program would enter the closure
        # of everything that depends on a block.
        "dut": attr.label(executable = True, cfg = "exec", mandatory = True),
        # The extracted netlist and the LVS report of its layout, for a
        # check after layout.
        "extracted": attr.label(allow_single_file = True),
        # The block's `name_<pdk>_layout`, for a block with a layout, whose
        # cells the planner reads for the layout's area and its fingers'
        # places.
        "layout": attr.label(providers = [LedareLayoutInfo]),
        "lvs": attr.label(allow_single_file = True),
        "pdk": attr.string(mandatory = True),
        # Whether it plans without the layout's cells, which a block with a
        # layout's check reads otherwise: of a sweep's variant before layout
        # that draws none (`ledare_sweep`'s `layout = False`), with no
        # `layout`. Its `dut` program then gives the block under test no
        # area and no fingers' places, and the runner reports a test that
        # reads the layout as an error. False, the default, gives every
        # other check's actions as they were.
        "without_cells": attr.bool(),
        "_answer": attr.label(
            default = "//ledare/spec/runner:answer",
            executable = True,
            cfg = "exec",
        ),
        "_compiler": attr.label(
            default = "//ledare/spec/measurements/framework:compile_rust",
            executable = True,
            cfg = "exec",
        ),
        "_runner": attr.label(
            default = "//ledare/spec/runner:spec_runner",
            executable = True,
            cfg = "exec",
        ),
    }),
)

# What the symmetry check's pool and readings take beside the PDK's files of
# `SIGNOFF_PDK_ATTRS` (`symmetry_inputs`): a block's, or a test's fixture's
# (`_PLANNED_ATTRS`).
SYMMETRY_ATTRS = dict(SIGNOFF_PDK_ATTRS, **dict(_PLANNED_ATTRS, **{
    # Ledare's estimates of a mismatch on the process, each the part that
    # programs read (`//ledare/pdk:<pdk>_<estimate>_read_binpb`), in their
    # names' order, which the units of a group of resistors or capacitors
    # deal as the block takes them.
    "estimates": attr.label_list(allow_files = [".binpb"]),
    # The layout's `name_<pdk>_extraction`, whose LedareExtractionInfo gives
    # the netlist extracted from it; none of a fixture, which gives its own.
    "extraction": attr.label(providers = [LedareExtractionInfo]),
}))

# The symmetry check's calibration's stages, of a fixture
# (ledare/signoff/measure/symmetry_plan.rs); a block's are its provider's
# (`symmetry_simulations`, ledare.bzl's `_SYMMETRY_STAGES`).
_CALIBRATION_SCHEDULE = simulation_schedule(stages = 3)

def symmetry_inputs(ctx):
    """What the symmetry check's planner and readings' program are given.

    The layout must be the block's, and the extraction the layout's; a
    fixture (`fixture`) gives its own netlist and what it takes of the
    estimates, and takes no `extraction` nor `max_conditions`.

    Args:
      ctx: The rule's context, with `SYMMETRY_ATTRS`.

    Returns:
      A struct of `args`, the arguments that name what the programs plan and
      read: the block and the layout's process; `files`, a list of (flag,
      File) pairs: the PDK's files (`signoff_pdk_files`), the netlist
      extracted from the layout (`--extracted`), the block's files
      (`signoff_block_files`), the estimates (`--estimate`) and the
      block's extraction's file of what it takes of them there
      (`--taken-estimates`), the names and the figures alone, which its
      groups of resistors and capacitors' units deal; and `schedule`, the
      symmetry test's.
    """
    planned = _planned_of(ctx)
    fixture = planned.fixture
    if fixture:
        if ctx.attr.extraction:
            fail("%s: a fixture gives its own extracted netlist, not `extraction`" % ctx.label)
        if planned.args:
            fail("%s: the symmetry check's planner plans every condition, so max_conditions is none of its" % ctx.label)
        if not (fixture.extracted and fixture.taken_estimates):
            fail("%s: %s is a fixture of no symmetry check, without an extracted netlist" % (ctx.label, ctx.attr.fixture.label))
        extracted = fixture.extracted
        taken = fixture.taken_estimates
        schedule = _CALIBRATION_SCHEDULE
    else:
        if not ctx.attr.extraction:
            fail("%s: a block's symmetry check reads its layout's `extraction`" % ctx.label)
        extracted = extracted_netlist(ctx.label, planned.layout, ctx.attr.extraction[LedareExtractionInfo])
        taken = planned.info.estimates[planned.pdk]["mismatch"]
        schedule = planned.info.symmetry_simulations
    return struct(
        args = [
            "--block=" + planned.block,
            "--pdk=" + planned.pdk,
        ],
        files = signoff_pdk_files(ctx) + [("--extracted", extracted)] +
                planned.files + [
            ("--estimate", found)
            for found in ctx.files.estimates
        ] + [("--taken-estimates", taken)],
        schedule = schedule,
    )

def _symmetry_simulations_impl(ctx):
    given = symmetry_inputs(ctx)
    return _pool(
        ctx,
        runner = ctx.attr._planner[DefaultInfo].files_to_run,
        args = given.args,
        files = given.files,
        schedule = given.schedule,
    )

# The simulations of the symmetry test of `block`'s `layout`: the
# calibration of the drops at the typical DC state that the block's spec
# declares, and of the passive units of its groups of resistors and
# capacitors, planned on the layout's process from the block's parameters,
# its spec of data's hooks and its requirements there, with the symmetry
# test's schedule, all of which it reads from the block's LedareBlockInfo,
# and from the layout's circuit, which it reads from the layout's
# LedareLayoutInfo, and its extraction's netlist, from the extraction's
# LedareExtractionInfo, which must be of the layout. Its planner is one
# program for every block and PDK, which the action gives the PDK's
# descriptor, its estimates of a mismatch and the coefficients of its
# estimates of each finger's stress, so that it carries none of the
# block's code (proposals/done/measurement_api.md, step 7).
symmetry_simulations = rule(
    implementation = _symmetry_simulations_impl,
    exec_groups = STALE_RESULTS_EXEC_GROUPS,
    attrs = dict(POOL_ATTRS, **dict(SYMMETRY_ATTRS, **{
        # The planner: the symmetry test's, a program apart from its
        # report's, ledare/signoff/symmetry/plan_rust.rs.
        "_planner": attr.label(
            default = "//ledare/signoff/symmetry:plan_rust",
            executable = True,
            cfg = "exec",
        ),
    })),
)

# The electromigration check's stages: at a DC state, the operating point,
# then each device held at its terminals' voltages; over an activity's
# period, its transient alone, in the first (`Measure::max_stages` in
# ledare/signoff/measure/layout_pool.rs).
_ELECTROMIGRATION_SCHEDULE = simulation_schedule(stages = 2)

def _electromigration_simulations_impl(ctx):
    return _layout_pool(ctx, _ELECTROMIGRATION_SCHEDULE, "--answers")

def _layout_pool(ctx, schedule, answers_flag):
    """A pool that a check of a layout plans, from its circuit.

    Args:
      ctx: The rule's context, with `_LAYOUT_POOL_ATTRS` and the planner,
        `_planner`, the check's Rust program, one for every block and PDK.
      schedule: A `simulation_schedule(...)` struct.
      answers_flag: The planner's flag of `answers`.

    Returns:
      The pool's providers.
    """
    planned = _planned_of(ctx)

    # A block without a spec declares no DC state or activity and has no
    # requirements: its pool plans nothing. A spec of data's hooks' file is
    # an input of each planning action, whose hooks the planner builds with
    # the runner's crate `spec_fixtures` (ledare/signoff/measure/hooks.rs).
    return _pool(
        ctx,
        runner = ctx.attr._planner[DefaultInfo].files_to_run,
        args = [
            "--pdk=" + planned.pdk,
            "--block=" + planned.block,
        ] + planned.args,
        # The PDK's files and the block's, and the PDK's electromigration
        # limits filled from Ledare's estimates, as the block takes those
        # that the planning reads, a column of the limits above the PDK's
        # hottest, which changes which temperatures they cover
        # (ledare/pdk/answers.bzl).
        files = signoff_pdk_files(ctx) + planned.files + [
            (answers_flag, ctx.file.answers),
        ],
        schedule = schedule,
    )

# What both pools that a check of a layout plans have (`_layout_pool`): a
# block's, or a test's fixture's (`_PLANNED_ATTRS`).
_LAYOUT_POOL_ATTRS = dict(POOL_ATTRS, **dict(SIGNOFF_PDK_ATTRS, **dict(_PLANNED_ATTRS, **{
    # The PDK's answers file of the pool's programs, the block's own,
    # compiled from what it takes of the estimates that the planning reads
    # (`_planned_answers` in ledare/ledare.bzl); a fixture's, the PDK's.
    "answers": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    # The block's `name_<pdk>_schematic_circuit`, in the place of `layout`,
    # of a sweep's variant that draws no layout (`ledare_sweep`'s
    # `layout = False`): the pool is planned from the circuit, which is
    # the schematic's either way (`drawn_or_circuit`).
    "circuit": attr.label(providers = [LedareCircuitInfo]),
})))

# The simulations of the electromigration test of `block`'s `layout`: the
# devices' currents at each DC state and over each activity's period that
# the block's spec declares, at the junction temperature and each supply
# that its use states and every MOSFET corner with every passive corner, a
# bench of each a condition, planned by the check's planner on the layout's
# process from the block's parameters and requirements there, which it
# reads from the block's LedareBlockInfo, and from the layout's circuit,
# which it reads from the layout's LedareLayoutInfo: the currents are the
# circuit's and the use's, not the drawn cells', so a layout that draws the
# same circuit otherwise simulates nothing again. It plans none where the
# check simulates nothing (a block whose spec declares no DC state and no
# activity) or fails before simulating (a PDK without limits, a use that
# states no lifetime).
electromigration_simulations = rule(
    implementation = _electromigration_simulations_impl,
    exec_groups = STALE_RESULTS_EXEC_GROUPS,
    attrs = dict(_LAYOUT_POOL_ATTRS, **{
        # The planner, a program apart from the report's
        # (ledare/signoff/measure/em_plan.rs), which no block's code is in.
        "_planner": attr.label(
            default = "//ledare/signoff/electromigration:plan_rust",
            executable = True,
            cfg = "exec",
        ),
    }),
)

# The hot carrier check's stage: over an activity's period, its transient
# alone (`Measure::Channels` in ledare/signoff/measure/layout_pool.rs).
_CHANNEL_SCHEDULE = simulation_schedule(stages = 1)

def _channel_simulations_impl(ctx):
    return _layout_pool(ctx, _CHANNEL_SCHEDULE, "--pool-answers")

# The simulations of the hot carrier test of `block`'s `layout`: each
# MOSFET's channel current over each activity's period, at every condition
# of the electromigration check's pool, a transient that saves every
# device's currents too, so that no request of that pool changes, planned
# by the check's planner as `electromigration_simulations` plans its own.
channel_simulations = rule(
    implementation = _channel_simulations_impl,
    exec_groups = STALE_RESULTS_EXEC_GROUPS,
    attrs = dict(_LAYOUT_POOL_ATTRS, **{
        # The planner, a program apart from the report's
        # (ledare/signoff/measure/channels_plan.rs), which no block's code
        # is in.
        "_planner": attr.label(
            default = "//ledare/signoff/hot_carriers:plan_rust",
            executable = True,
            cfg = "exec",
        ),
    }),
)
