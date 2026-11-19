"""A spec check of a bench and a spec as data, planned and simulated by the
runner.

The runner (ledare/spec/runner) plans a spec check as calls on its types'
programs (decisions/specs.md, "The runner plans a spec check as calls on
its types' programs, ..."): a Python program of the framework's writes what
only Python builds of the block (ledare/spec/dut), the runner writes each
type's calls from the bench, the spec and that, and each type's program
answers its calls in an action of its own (`spec_runner_plan`). Its pool
simulates what they plan, round by round, through the Python pools' merge,
round copy and solver actions, and calls them again to extract each call's
result (`spec_runner_simulations`); and its report evaluates the spec's
expectations on those results and writes what a Python check's report
holds (`spec_runner_report`). A spec of data's file (`spec_data`) is what a
check's program imports as a spec's class, whose hooks the runner's crate
builds (ledare/spec/data_spec.py).
"""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("//ledare:block_info.bzl", "LedareBlockInfo", "check_process")
load("//ledare:listing.bzl", "ESTIMATE_READERS", "estimate_arguments", "estimates_of", "estimates_planned", "estimates_read_by")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//ledare:users.bzl", "USERS")
load("//ledare/layout:layout.bzl", "LedareLayoutInfo")
load("//ledare/spec:simulation.bzl", "POOL_ATTRS", "SimulationsInfo", "merged_stage", "solved", "spec_cells")
load("//ledare/spec/measurements:measurement.bzl", "LedareMeasurementInfo")

visibility(USERS)

LedareRunnerPlanInfo = provider(
    doc = """The first round of a runner's spec check: its calls and their
responses, which its pool gathers and later rounds take again.""",
    fields = {
        "bench": "The File of the bench, `<block>.bench`.",
        "block_under_test": """The File of what the block's Python wrote of
it (`BlockUnderTest`).""",
        "descriptors": """The File of the descriptors of the block's
messages and ledare.Condition's.""",
        "parameters_type": "The full name of the block's parameters' message.",
        "requests": """Dict from each type's name to the File of its first
round's calls.""",
        "requirements_type": "The full name of its requirements' message.",
        "responses": """Dict from each type's name to the File of its
program's responses to them.""",
        "spec": "The File of the spec, `<spec>.spec`.",
        "stages": """The stages that the block's schedule allocates its
spec checks' pools (`simulation_schedule`).""",
        "types": """The bench's types, each its LedareMeasurementInfo, in
their order.""",
        "unsimulated": """The kinds of simulation that the block's checks
leave out, sorted.""",
    },
)

def _spec_plan_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    cells = spec_cells(ctx.label, info, pdk, ctx.attr.layout)
    files = [
        (flag, file)
        for flag, file in (("--cells", cells), ("--extracted", ctx.file.extracted), ("--lvs", ctx.file.lvs))
        if file
    ]
    parameters_file = info.parameters_files[pdk]
    requirements_file = info.requirements_files[pdk]

    # What only Python builds of the block, with what it takes of Ledare's
    # estimates, as the Python check's planning takes them.
    block = ctx.actions.declare_file(ctx.label.name + "/block_under_test.binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr.dut[DefaultInfo].files_to_run,
        args = [
            "--generator=" + info.generator,
            "--pdk=" + pdk,
            "--block=" + info.block,
            "--parameters-file=" + parameters_file.path,
            "--requirements-file=" + requirements_file.path,
            "--requirements-type=" + ctx.attr.requirements_type,
        ] + [flag + "=" + file.path for flag, file in files] + estimate_arguments(
            info.declined_estimates,
            info.estimate_overrides,
            pdk,
            "mismatch",
        ) + estimate_arguments(
            info.declined_estimates,
            info.estimate_overrides,
            pdk,
            "stress",
        ) + (["--process=" + ctx.attr.process] if ctx.attr.process else []) + ["--out=" + block.path],
        inputs = [parameters_file, requirements_file] + [file for _, file in files],
        outputs = [block],
        mnemonic = "LedareBlockUnderTest",
        progress_message = "Building the block under test of %{label}",
    )

    types = [found[LedareMeasurementInfo] for found in ctx.attr.types]
    names = [found.name for found in types]
    if len(names) != len({name: None for name in names}):
        fail("%s: two types are named alike among %s" % (ctx.label, names))
    requests = {
        found.name: ctx.actions.declare_file("%s/%s_requests.binpb" % (ctx.label.name, found.name))
        for found in types
    }
    single_cpu_action(
        ctx,
        runner = ctx.attr._runner[DefaultInfo].files_to_run,
        args = [
            "plan",
            "--bench=" + ctx.file.bench.path,
            "--spec=" + ctx.file.spec.path,
            "--descriptors=" + ctx.file.descriptors.path,
            "--parameters-type=" + ctx.attr.parameters_type,
            "--requirements-type=" + ctx.attr.requirements_type,
            "--block=" + block.path,
            "--stages=%d" % info.simulations.stages,
        ] + ["--unsimulated=" + kind for kind in sorted(info.unsimulated)] + [
            "--type=%s=%s" % (found.name, found.description.path)
            for found in types
        ] + [
            "--requests=%s=%s" % (found.name, requests[found.name].path)
            for found in types
        ],
        inputs = [ctx.file.bench, ctx.file.spec, ctx.file.descriptors, block] + [
            found.description
            for found in types
        ],
        outputs = requests.values(),
        mnemonic = "LedareRunnerPlan",
        progress_message = "Planning %{label}",
    )

    # Each type's program answers its calls in an action of its own.
    responses = {}
    for found in types:
        answered = ctx.actions.declare_file("%s/%s_responses.binpb" % (ctx.label.name, found.name))
        single_cpu_action(
            ctx,
            runner = found.program,
            args = [
                "--requests=" + requests[found.name].path,
                "--responses=" + answered.path,
            ],
            inputs = [requests[found.name]],
            outputs = [answered],
            mnemonic = "LedareMeasurementCalls",
            progress_message = "Calling %s for %%{label}" % found.name,
        )
        responses[found.name] = answered
    return [
        DefaultInfo(files = depset(responses.values())),
        OutputGroupInfo(
            block_under_test = depset([block]),
            requests = depset(requests.values()),
        ),
        LedareRunnerPlanInfo(
            bench = ctx.file.bench,
            block_under_test = block,
            descriptors = ctx.file.descriptors,
            parameters_type = ctx.attr.parameters_type,
            requests = requests,
            requirements_type = ctx.attr.requirements_type,
            responses = responses,
            spec = ctx.file.spec,
            stages = info.simulations.stages,
            types = types,
            unsimulated = sorted(info.unsimulated),
        ),
    ]

_spec_plan = rule(
    implementation = _spec_plan_impl,
    doc = """The runner's plan of a spec check of a bench and a spec as data:
each type's calls, `<name>/<type>_requests.binpb` (the `requests` output
group), and its program's responses, `<name>/<type>_responses.binpb`, its
files; and what the block's Python wrote of it,
`<name>/block_under_test.binpb` (`block_under_test`).""",
    attrs = {
        # The bench and the spec, `<block>.bench` and `<spec>.spec`.
        "bench": attr.label(allow_single_file = [".bench"], mandatory = True),
        # The block's `name` (`name_library` for an unfinished block),
        # whose LedareBlockInfo says
        # what to build and plan, as a Python check's planning reads it.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The descriptors of the block's parameters and requirements, and of
        # ledare.Condition, which a bench's and a spec's expressions read.
        "descriptors": attr.label(allow_single_file = [".binpb"], mandatory = True),
        # The program that writes what only Python builds of the block,
        # which `spec_runner_plan` makes.
        "dut": attr.label(executable = True, cfg = "exec", mandatory = True),
        # The extracted netlist and the LVS report of its layout, for a
        # check after layout.
        "extracted": attr.label(allow_single_file = True),
        # The block's `name_<pdk>_layout`, for a block with a layout.
        "layout": attr.label(providers = [LedareLayoutInfo]),
        "lvs": attr.label(allow_single_file = True),
        # The full names of the block's parameters' and requirements'
        # messages.
        "parameters_type": attr.string(mandatory = True),
        "pdk": attr.string(mandatory = True),
        # The module that states the gradients across the die that every
        # spec assumes, as blocks/process.py does, which the program that
        # `dut` names imports.
        "process": attr.string(),
        "requirements_type": attr.string(mandatory = True),
        "spec": attr.label(allow_single_file = [".spec"], mandatory = True),
        # The measurement types that the bench instantiates, each
        # `ledare_measurement`'s `name`.
        "types": attr.label_list(mandatory = True, providers = [LedareMeasurementInfo]),
        "_runner": attr.label(
            default = "//ledare/spec/runner:spec_runner",
            executable = True,
            cfg = "exec",
        ),
    },
)

def spec_runner_plan(
        name,
        block,
        schematic,
        pdk,
        bench,
        spec,
        types,
        descriptors,
        parameters_type,
        requirements_type,
        layout = None,
        extracted = None,
        lvs = None,
        process = None,
        tags = []):
    """The runner's plan of a spec check of a bench and a spec as data.

    Makes `name`, the plan (`_spec_plan`), and `name_block_under_test`, the
    program that writes what only Python builds of the block
    (ledare/spec/dut/dut.py), which imports the block's code without its
    layout's, the PDK's descriptor and Ledare's estimates on it, as a
    Python check's planner does, and the module of the gradients that every
    spec assumes. Both are test-only, as a check's are.

    Args:
      name: The plan's name.
      block: The block's `name` (`name_library` for an unfinished block),
        which returns its LedareBlockInfo.
      schematic: The block's code without its layout's, `name_schematic`
        (`name_library_schematic`).
      pdk: The process, one of the block's.
      bench: The bench file, `<block>.bench`.
      spec: The spec file, `<spec>.spec`.
      types: The measurement types that the bench instantiates.
      descriptors: The descriptor set of the block's messages and
        ledare.Condition's (`descriptor_set` of ledare/layout/stick).
      parameters_type: The full name of the block's parameters' message.
      requirements_type: The full name of its requirements' message.
      layout: The block's `name_<pdk>_layout`, for a block with a layout.
      extracted: The extracted netlist, for a check after layout.
      lvs: The LVS report of the layout, with `extracted`.
      process: The py_library of the module that states the gradients
        across the die that every spec assumes, `//blocks:process`, whose
        module is its package's path and its name.
      tags: The targets' tags.
    """
    dut = name + "_block_under_test"
    module = None
    if process:
        found = native.package_relative_label(process)
        module = (found.package + "/" + found.name).replace("/", ".")
    py_binary(
        name = dut,
        testonly = True,
        main_module = "ledare.spec.dut.dut",
        tags = tags,
        deps = [
            schematic,
            "//ledare/pdk:" + pdk + "_descriptor",
            "//ledare/spec/dut",
        ] + [
            "//ledare/pdk:%s_%s" % (pdk, estimate)
            for estimate in estimates_of(pdk, "mismatch") + estimates_of(pdk, "stress")
        ] + ([process] if process else []),
    )
    _spec_plan(
        name = name,
        testonly = True,
        bench = bench,
        block = block,
        descriptors = descriptors,
        dut = ":" + dut,
        extracted = extracted,
        layout = layout,
        lvs = lvs,
        parameters_type = parameters_type,
        pdk = pdk,
        process = module,
        requirements_type = requirements_type,
        spec = spec,
        tags = tags,
        types = types,
    )

def check_libraries(pdk):
    """The libraries of `pdk` that the checks' programs load.

    The PDK's descriptor and sign-off figures, and Ledare's estimates that
    the checks read, that the electromigration check's pool's planning
    reads, that a Monte Carlo sample deals and the coefficients of those
    of a finger's stress, each its library, as the checks' programs have
    them (ledare/ledare.bzl, `_layout_checks`): for a test that runs the
    checks in process on a spec of data's hooks (blocks/ota,
    `ota_hooks_test`).

    Args:
      pdk: The process.

    Returns:
      The libraries' labels, sorted.
    """
    estimates = {
        found: True
        for reader in ESTIMATE_READERS
        for found in estimates_read_by(pdk, reader)
    }
    for found in estimates_planned(pdk) + estimates_of(pdk, "mismatch"):
        estimates[found] = True
    return sorted(
        ["//ledare/pdk:%s_%s" % (pdk, library) for library in ["descriptor", "signoff"] + estimates.keys()] +
        ["//ledare/pdk:%s_%s_coefficients" % (pdk, found) for found in estimates_of(pdk, "stress")],
    )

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

def _read_args(results, mismatch_results):
    """The runner's arguments that name a pool's results."""
    return ["--results=" + found.path for found in results] + [
        "--mismatch-results=" + found.path
        for found in mismatch_results
    ]

def _spec_runner_simulations_impl(ctx):
    plan = ctx.attr.plan[LedareRunnerPlanInfo]
    runner = ctx.attr._runner[DefaultInfo].files_to_run
    reused = ctx.attr.reused[SimulationsInfo] if ctx.attr.reused else None
    types = plan.types
    block = plan.block_under_test
    first = [plan.requests[found.name] for found in types]
    first_args = ["--first=%s=%s" % (found.name, plan.requests[found.name].path) for found in types]

    # The results that each round reads, a reused pool's and its own.
    results = list(reused.results) if reused else []
    mismatch_results = list(reused.mismatch_results) if reused else []
    previous = None
    first_plan = []

    for stage in range(plan.stages + 1):
        if stage == 0:
            responses = plan.responses
        else:
            # A search's advances of its last stage.
            calls = {
                found.name: ctx.actions.declare_file("%s/round_%d/%s_requests.binpb" % (ctx.label.name, stage, found.name))
                for found in types
            }
            single_cpu_action(
                ctx,
                runner = runner,
                args = [
                    "advance",
                    "--previous=" + previous.path,
                    "--block=" + block.path,
                ] + first_args + _read_args(results, mismatch_results) + [
                    "--requests=%s=%s" % (name, file.path)
                    for name, file in calls.items()
                ],
                inputs = [previous, block] + first + results + mismatch_results,
                outputs = calls.values(),
                mnemonic = "LedareRunnerAdvance",
                progress_message = "Advancing round %d of %%{label}" % stage,
            )
            responses = {
                found.name: _answered(
                    ctx,
                    found,
                    calls[found.name],
                    "%s/round_%d/%s_responses.binpb" % (ctx.label.name, stage, found.name),
                )
                for found in types
            }

        # The round's plan and requests, as a Python pool's planning writes
        # them, through the planning tool, which copies a round whose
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
        if stage == plan.stages:
            gathering.append("--simulation-final")
        single_cpu_action(
            ctx,
            runner = ctx.attr._plan[DefaultInfo].files_to_run,
            args = [runner.executable.path] + gathering,
            inputs = inputs,
            outputs = [manifest, request_dir],
            tools = [runner],
            mnemonic = "LedarePlan",
        )
        if stage == 0:
            first_plan = [manifest, request_dir]
        merged, unique, dealt = merged_stage(ctx, stage, manifest, request_dir)
        previous = merged
        if stage == plan.stages:
            break
        for stage_requests, name, models, into, kept in [
            (unique, "results_%d", ctx.file.models, results, reused.results if reused else []),
            (dealt, "mismatch_results_%d", ctx.file.mismatch_models, mismatch_results, reused.mismatch_results if reused else []),
        ]:
            simulated = stage_requests
            if reused:
                # Only the sessions whose results the reused pool lacks.
                fresh = ctx.actions.declare_directory("%s/fresh_%s" % (ctx.label.name, name % stage))
                single_cpu_action(
                    ctx,
                    runner = runner,
                    args = ["fresh", "--requests=" + stage_requests.path, "--out=" + fresh.path] + [
                        "--reused=" + found.path
                        for found in kept
                    ],
                    inputs = [stage_requests] + kept,
                    outputs = [fresh],
                    mnemonic = "LedareRunnerFresh",
                    progress_message = "Finding the fresh sessions of %{label}",
                )
                simulated = fresh
            into.append(solved(ctx, simulated, models, name % stage))

    # Each call's extraction from its last stage's results.
    calls = {
        found.name: ctx.actions.declare_file("%s/extract/%s_requests.binpb" % (ctx.label.name, found.name))
        for found in types
    }
    refused = ctx.actions.declare_file(ctx.label.name + "/extract/refused.binpb")
    single_cpu_action(
        ctx,
        runner = runner,
        args = [
            "extract",
            "--plan=" + previous.path,
            "--block=" + block.path,
            "--refused=" + refused.path,
        ] + first_args + _read_args(results, mismatch_results) + [
            "--requests=%s=%s" % (name, file.path)
            for name, file in calls.items()
        ],
        inputs = [previous, block] + first + results + mismatch_results,
        outputs = calls.values() + [refused],
        mnemonic = "LedareRunnerExtract",
        progress_message = "Extracting %{label}",
    )
    answered = [
        _answered(ctx, found, calls[found.name], "%s/extract/%s_responses.binpb" % (ctx.label.name, found.name))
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
        DefaultInfo(files = depset([extracted])),
        OutputGroupInfo(
            first_plan = depset(first_plan),
            plan = depset([previous]),
            pool = depset([previous] + results + mismatch_results),
        ),
        SimulationsInfo(manifest = previous, results = results, mismatch_results = mismatch_results),
    ]

_spec_runner_simulations = rule(
    implementation = _spec_runner_simulations_impl,
    doc = """A runner's spec check's pool: its plan's simulations, round by
round, and each call's extraction, `<name>/extracted.binpb`, a `Responses`
of each call's result or why it has none, by its id, its file; its rounds'
files as a Python pool's, `<name>/stage_<n>_plan.binpb`, `requests_<n>`,
`results_<n>` and the others, and its SimulationsInfo; its last merged plan
(the `plan` output group).""",
    attrs = dict(POOL_ATTRS, **{
        # The check's first round, `spec_runner_plan`'s.
        "plan": attr.label(mandatory = True, providers = [LedareRunnerPlanInfo]),
        # A pool of the same block, PDK and models, whose results the pool
        # takes for the sessions that it simulated, by their digests, and
        # simulates only the others: the Python check's, while the two run
        # side by side, as a solver action's key holds its pool's paths, so
        # that no other pool's action can share it.
        "reused": attr.label(providers = [SimulationsInfo]),
        "_answer": attr.label(
            default = "//ledare/spec/runner:answer",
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

def spec_runner_simulations(name, plan, pdk, reused = None, tags = []):
    """A runner's spec check's pool, of `plan`'s calls on `pdk`.

    Args:
      name: The pool's name.
      plan: The check's `spec_runner_plan`.
      pdk: The process, the plan's.
      reused: A pool of the same check whose results it takes, by their
        sessions' digests, rather than simulating them again: the Python
        check's, `<check>_simulations`, while both run.
      tags: The target's tags.
    """
    _spec_runner_simulations(
        name = name,
        testonly = True,
        plan = plan,
        reused = reused,
        models = "//ledare/pdk:" + pdk + "_models",
        mismatch_models = "//ledare/pdk:" + pdk + "_mismatch_models",
        tags = tags,
    )

def _spec_runner_report_impl(ctx):
    plan = ctx.attr.plan[LedareRunnerPlanInfo]
    pool = ctx.attr.simulations[SimulationsInfo]
    extracted = ctx.file.simulations
    report = ctx.actions.declare_file(ctx.label.name + ".txtpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr._runner[DefaultInfo].files_to_run,
        args = [
            "report",
            "--bench=" + plan.bench.path,
            "--spec=" + plan.spec.path,
            "--descriptors=" + plan.descriptors.path,
            "--parameters-type=" + plan.parameters_type,
            "--requirements-type=" + plan.requirements_type,
            "--block=" + plan.block_under_test.path,
        ] + ["--unsimulated=" + kind for kind in plan.unsimulated] + [
            "--type=%s=%s" % (found.name, found.description.path)
            for found in plan.types
        ] + ["--plan=" + pool.manifest.path] + _read_args(pool.results, pool.mismatch_results) + [
            "--extracted=" + extracted.path,
            "--out=" + report.path,
        ],
        inputs = [
            plan.bench,
            plan.spec,
            plan.descriptors,
            plan.block_under_test,
            pool.manifest,
            extracted,
        ] + [found.description for found in plan.types] + pool.results + pool.mismatch_results,
        outputs = [report],
        mnemonic = "LedareRunnerReport",
        progress_message = "Writing the report of %{label}",
    )
    return [DefaultInfo(files = depset([report]))]

_spec_runner_report = rule(
    implementation = _spec_runner_report_impl,
    doc = """A runner's spec check's report, `<name>.txtpb`, as a Python
check writes it: the spec's expectations evaluated on each call's
extraction, with what the block's Python wrote of it, the pool's plan and
what its sessions read back.""",
    attrs = {
        # The check's first round, `spec_runner_plan`'s.
        "plan": attr.label(mandatory = True, providers = [LedareRunnerPlanInfo]),
        # The check's pool, `spec_runner_simulations`', whose file is each
        # call's extraction.
        "simulations": attr.label(
            allow_single_file = [".binpb"],
            mandatory = True,
            providers = [SimulationsInfo],
        ),
        "_runner": attr.label(
            default = "//ledare/spec/runner:spec_runner",
            executable = True,
            cfg = "exec",
        ),
    },
)

def spec_runner_report(name, plan, simulations, tags = []):
    """A runner's spec check's report, `name.txtpb`.

    Args:
      name: The report's name.
      plan: The check's `spec_runner_plan`.
      simulations: The check's `spec_runner_simulations`, of `plan`.
      tags: The target's tags.
    """
    _spec_runner_report(
        name = name,
        testonly = True,
        plan = plan,
        simulations = simulations,
        tags = tags,
    )

def _spec_data_impl(ctx):
    types = [found[LedareMeasurementInfo] for found in ctx.attr.types]
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr._writer[DefaultInfo].files_to_run,
        args = [
            "--bench=" + ctx.file.bench.path,
            "--spec=" + ctx.file.spec.path,
            "--descriptors=" + ctx.file.descriptors.path,
        ] + ["--type=%s=%s" % (found.name, found.description.path) for found in types] + [
            "--module=%s=%s" % (found.name, found.module)
            for found in types
        ] + [
            "--parameters-type=" + ctx.attr.parameters_type,
            "--requirements-type=" + ctx.attr.requirements_type,
            "--out=" + out.path,
        ],
        inputs = [ctx.file.bench, ctx.file.spec, ctx.file.descriptors] + [found.description for found in types],
        outputs = [out],
        mnemonic = "LedareSpecData",
        progress_message = "Writing the spec of data %{label}",
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

_spec_data = rule(
    implementation = _spec_data_impl,
    doc = """A spec of data and what reads it, in one file, `<name>.binpb`
(a `ledare.spec.DataSpec`), whose reference
`ledare.spec.data_spec:<its path in the runfiles>` a check's program
imports as a spec's class (ledare/spec/data_spec.py).""",
    attrs = {
        "bench": attr.label(allow_single_file = [".bench"], mandatory = True),
        # The descriptors of the block's messages and ledare.Condition's.
        "descriptors": attr.label(allow_single_file = [".binpb"], mandatory = True),
        "parameters_type": attr.string(mandatory = True),
        "requirements_type": attr.string(mandatory = True),
        "spec": attr.label(allow_single_file = [".spec"], mandatory = True),
        # The measurement types that the bench instantiates.
        "types": attr.label_list(mandatory = True, providers = [LedareMeasurementInfo]),
        "_writer": attr.label(
            default = "//ledare/spec:data_spec_writer",
            executable = True,
            cfg = "exec",
        ),
    },
)

def spec_data(name, bench, spec, descriptors, types, parameters_type, requirements_type, testonly = False, tags = []):
    """A spec of data in one file, `name.binpb`, which a check reads.

    A check's program imports its spec's class by the reference
    `ledare.spec.data_spec:<the file's path in the runfiles>`, as a Python
    spec's by `module:Class` (ledare/spec/data_spec.py).

    Args:
      name: The file's target.
      bench: The bench file, `<block>.bench`.
      spec: The spec file, `<spec>.spec`.
      descriptors: The descriptor set of the block's messages and
        ledare.Condition's.
      types: The measurement types that the bench instantiates.
      parameters_type: The full name of the block's parameters' message.
      requirements_type: The full name of its requirements' message.
      testonly: Whether the target is test-only, as its descriptors are
        while the block's spec is Python's.
      tags: The target's tags.
    """
    _spec_data(
        name = name,
        testonly = testonly,
        bench = bench,
        descriptors = descriptors,
        parameters_type = parameters_type,
        requirements_type = requirements_type,
        spec = spec,
        tags = tags,
        types = types,
    )
