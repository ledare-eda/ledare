"""Shared solver sessions with dynamic request counts and bounded stage depth."""

load("//ledare:block_info.bzl", "LedareBlockInfo", "check_process")
load("//ledare:listing.bzl", "estimate_arguments", "planned_estimate_arguments")
load("//ledare:single_cpu.bzl", "SINGLE_CPU_ENV", "single_cpu_action")
load("//ledare:users.bzl", "USERS")
load("//ledare/layout:layout.bzl", "LedareExtractionInfo", "LedareLayoutInfo", "extracted_netlist", "layout_process")

visibility(USERS)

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

def block_arguments(info, pdk):
    """What names a spec check's block to the runner, from its provider.

    The runner is ledare/spec/runner.py, which plans a pool's simulations
    and checks the spec. These are the arguments that every spec check of
    the block on `pdk` passes it, in planning and in its report's actions
    (ledare/spec/report.bzl), but for the files (the layout's cells
    among them: `spec_cells`).

    Args:
      info: The block's LedareBlockInfo.
      pdk: The process, one of `info.processes`.

    Returns:
      A list of arguments: the generator, the spec, the process and the
      block's label; each kind of simulation that the block's checks
      leave out (its `unsimulated`), by its key alone; and each of
      Ledare's estimates of a mismatch on `pdk` that the block declines, by
      its name, or gives its own figure for, with the figure, which the
      samples deal by (`estimate_arguments` in ledare/listing.bzl): so
      that an edit of a reason, which the tests and tables give, reruns no
      action.
    """
    check_process(info, pdk)
    return [
        "--generator=" + info.generator,
        "--spec=" + info.spec,
        "--pdk=" + pdk,
        "--block=" + info.block,
    ] + ["--unsimulated=" + kind for kind in sorted(info.unsimulated)] + estimate_arguments(
        info.declined_estimates,
        info.estimate_overrides,
        pdk,
        "mismatch",
    ) + estimate_arguments(
        info.declined_estimates,
        info.estimate_overrides,
        pdk,
        "stress",
    )

def spec_cells(label, info, pdk, layout):
    """The cells that a spec check of a block on `pdk` reads, or None.

    A block with a layout generator has a layout action on each process,
    `name_<pdk>_layout`, whose cells its spec checks and their planning read
    (the runner's `--cells`), for the layout's area and its fingers' places,
    rather than drawing the layout again; so a layout that can't be drawn
    fails them to build (decisions/specs.md, "Area, power and delay"). It
    fails, naming the rule's target `label`, if the block has a layout
    generator and `layout` is None, or if `layout` is another block's or
    on another process.

    Args:
      label: The rule's label.
      info: The block's LedareBlockInfo.
      pdk: The process.
      layout: The target of the block's `name_<pdk>_layout`, which returns
        its LedareLayoutInfo, or None for a block without a layout.

    Returns:
      The File of the layout's cells, or None.
    """
    if not layout:
        if info.layout:
            fail("%s: %s has a layout generator, so its spec check reads the cells that its layout action draws, `layout`" % (label, info.block))
        return None
    drawn = layout[LedareLayoutInfo]
    process = layout_process(label, info, drawn)
    if process != pdk:
        fail("%s: the layout is %s's on %s, not on %s" % (label, info.block, process, pdk))
    return drawn.cells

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

def _pool(ctx, *, runner, args, parameters_file, requirements_file, files, schedule):
    """Plans and simulates a pool's stages; returns the pool's providers.

    Args:
      ctx: The rule's context, with the attributes that both pools have:
        `models`, `mismatch_models` and the private tools.
      runner: The planner's FilesToRunProvider.
      args: The planner's first arguments, which say what it plans.
      parameters_file: The File of the parameters that it plans with.
      requirements_file: The File of the requirements, or None for a block
        without a spec.
      files: A list of (flag, File) pairs, further inputs of the planner,
        each passed as `<flag>=<path>`, in order.
      schedule: A `simulation_schedule(...)` struct.
    """
    previous = None
    results = []
    mismatch_results = []

    # The first round's plan and requests, before any simulation, which a
    # test of the runner of data compares its own with (`first_plan`).
    first_plan = []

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
            "--input-paths",
            "--parameters-file=" + parameters_file.path,
            "--simulation-plan-out=" + manifest.path,
            "--simulation-requests-out=" + request_dir.path,
            "--simulation-stages=" + str(schedule.stages),
        ] + (["--requirements-file=" + requirements_file.path] if requirements_file else []) + [
            flag + "=" + file.path
            for flag, file in files
        ]
        inputs = [parameters_file] + ([requirements_file] if requirements_file else []) + [file for _, file in files] + results + mismatch_results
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
        if stage == 0:
            first_plan = [manifest, request_dir]
        merged, unique, dealt = merged_stage(ctx, stage, manifest, request_dir)
        previous = merged
        if stage < schedule.stages:
            results.append(solved(ctx, unique, ctx.file.models, "results_%d" % stage))
            mismatch_results.append(
                solved(ctx, dealt, ctx.file.mismatch_models, "mismatch_results_%d" % stage),
            )
    return [
        DefaultInfo(files = depset([previous] + results + mismatch_results)),
        OutputGroupInfo(first_plan = depset(first_plan)),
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
}

def _spec_simulations_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    args = block_arguments(info, pdk)
    cells = spec_cells(ctx.label, info, pdk, ctx.attr.layout)
    return _pool(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = args,
        parameters_file = info.parameters_files[pdk],
        requirements_file = info.requirements_files[pdk],
        files = [
            (flag, file)
            for flag, file in (("--cells", cells), ("--extracted", ctx.file.extracted), ("--lvs", ctx.file.lvs))
            if file
        ],
        schedule = info.simulations,
    )

# The simulations of a spec check of `block` on `pdk`, before layout or,
# with `extracted` and `lvs`, after it: planned by `runner` from the block's
# parameters and requirements on the process, with the block's schedule,
# all of which it reads from the block's LedareBlockInfo, and for a block
# with a layout, from the cells that its layout action drew, which it reads
# from the layout's LedareLayoutInfo.
spec_simulations = rule(
    implementation = _spec_simulations_impl,
    attrs = dict(POOL_ATTRS, **{
        # The block's `name` (`name_library` for an unfinished
        # block, or for one without a spec), whose LedareBlockInfo
        # says what to plan.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The extracted netlist and the LVS report of its layout, for a
        # check after layout.
        "extracted": attr.label(allow_single_file = True),
        # The block's `name_<pdk>_layout`, for a block with a layout, whose
        # cells the planner reads for the layout's area and its fingers'
        # places.
        "layout": attr.label(providers = [LedareLayoutInfo]),
        "lvs": attr.label(allow_single_file = True),
        "pdk": attr.string(mandatory = True),
        # The planner: the spec check's own program, ledare/spec/runner.py
        # as a binary that imports the block's code without its layout's
        # (`name_schematic`) and its PDK's descriptor, which the macro that
        # makes the check makes beside it. It isn't the provider's: with it,
        # every planner would enter the closure of everything that depends
        # on a block.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
    }),
)

def _symmetry_simulations_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    return _pool(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        # A block without a spec declares no DC state and has no
        # requirements.
        # And what the block takes of Ledare's estimates of a mismatch,
        # which its groups of resistors and capacitors' units deal.
        args = [
            "symmetry-plan",
            "--pdk=" + pdk,
            "--generator=" + info.generator,
        ] + (["--spec=" + info.spec] if info.spec else []) + estimate_arguments(
            info.declined_estimates,
            info.estimate_overrides,
            pdk,
            "mismatch",
        ),
        parameters_file = info.parameters_files[pdk],
        requirements_file = info.requirements_files[pdk] if info.spec else None,
        files = [
            ("--extracted", extracted_netlist(ctx.label, layout, ctx.attr.extraction[LedareExtractionInfo])),
            ("--circuit", layout.circuit),
        ],
        schedule = info.symmetry_simulations,
    )

# The simulations of the symmetry test of `block`'s `layout`: the
# calibration of the drops at the typical DC state that the block's spec
# declares, planned by `runner` on the layout's process from the block's
# parameters and requirements there, with the symmetry test's schedule, all
# of which it reads from the block's LedareBlockInfo, and from the layout's
# circuit, which it reads from the layout's LedareLayoutInfo, and its
# extraction's netlist, from the extraction's LedareExtractionInfo, which
# must be of the layout.
symmetry_simulations = rule(
    implementation = _symmetry_simulations_impl,
    attrs = dict(POOL_ATTRS, **{
        # The block's `name` (`name_library` for an unfinished
        # block, or for one without a spec), whose LedareBlockInfo
        # says what to plan.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The layout's `name_<pdk>_extraction`, whose LedareExtractionInfo
        # gives the netlist extracted from it.
        "extraction": attr.label(mandatory = True, providers = [LedareExtractionInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The planner: the symmetry test's own program,
        # ledare/signoff/symmetry/check.py as a binary that imports the block's code
        # and its PDK, which the macro makes beside the test, as
        # `spec_simulations`'s.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
    }),
)

# The electromigration check's stages: at a DC state, the operating point,
# then each device held at its terminals' voltages (`max_stages` of
# `_DcTerminals.terminals` in ledare/signoff/electromigration/simulation.py);
# over an activity's period, its transient alone, in the first.
_ELECTROMIGRATION_SCHEDULE = simulation_schedule(stages = 2)

def _electromigration_simulations_impl(ctx):
    return _layout_pool(ctx, _ELECTROMIGRATION_SCHEDULE)

def _layout_pool(ctx, schedule):
    """A pool that a check of a layout plans, from its circuit.

    Args:
      ctx: The rule's context: `block`, `layout` and the planner, `runner`,
        whose `plan` command plans the pool.
      schedule: A `simulation_schedule(...)` struct.

    Returns:
      The pool's providers.
    """
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)

    # A block without a spec declares no DC state or activity and has no
    # requirements: its pool plans nothing.
    return _pool(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
                   "plan",
                   "--pdk=" + pdk,
                   "--block=" + info.block,
                   "--generator=" + info.generator,
               ] + (["--spec=" + info.spec] if info.spec else []) +
               # What the block takes of Ledare's estimates that the planning
               # reads, a column of the limits above the PDK's hottest, which
               # changes which temperatures they cover, without why.
               planned_estimate_arguments(info.declined_estimates, info.estimate_overrides, pdk),
        parameters_file = info.parameters_files[pdk],
        requirements_file = info.requirements_files[pdk] if info.spec else None,
        files = [("--circuit", layout.circuit)],
        schedule = schedule,
    )

# The simulations of the electromigration test of `block`'s `layout`: the
# devices' currents at each DC state and over each activity's period that
# the block's spec declares, at the junction temperature and each supply
# that its use states and every MOSFET corner with every passive corner, a
# bench of each a condition, planned by `runner` on the layout's process
# from the block's parameters and requirements there, which it reads from
# the block's LedareBlockInfo, and from the layout's circuit, which it
# reads from the layout's LedareLayoutInfo: the currents are the circuit's
# and the use's, not the drawn cells', so a layout that draws the same
# circuit otherwise simulates nothing again. It plans none where the check
# simulates nothing (a block whose spec declares no DC state and no
# activity) or fails before simulating (a PDK without limits, a use that
# states no lifetime).
electromigration_simulations = rule(
    implementation = _electromigration_simulations_impl,
    attrs = dict(POOL_ATTRS, **{
        # The block's `name` (`name_library` for an unfinished
        # block, or for one without a spec), whose LedareBlockInfo
        # says what to plan.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The planner: the electromigration test's own program,
        # ledare/signoff/electromigration/main.py as a binary that imports
        # the block's code and its PDK, which the macro makes beside the
        # test, as `symmetry_simulations`'s.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
    }),
)

# The hot carrier check's stage: over an activity's period, its transient
# alone (`_ActivityChannels` in ledare/signoff/channels.py).
_CHANNEL_SCHEDULE = simulation_schedule(stages = 1)

def _channel_simulations_impl(ctx):
    return _layout_pool(ctx, _CHANNEL_SCHEDULE)

# The simulations of the hot carrier test of `block`'s `layout`: each
# MOSFET's channel current over each activity's period, at every condition
# of the electromigration check's pool, a transient that saves every
# device's currents too, so that no request of that pool changes, planned
# by `runner` as `electromigration_simulations` plans its own.
channel_simulations = rule(
    implementation = _channel_simulations_impl,
    attrs = dict(POOL_ATTRS, **{
        # The block's `name`, as `electromigration_simulations`'.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The planner: the hot carrier test's own program,
        # ledare/signoff/hot_carriers/hot_carriers_main.py as a binary that
        # imports the block's code and its PDK.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
    }),
)
