"""Shared solver sessions with dynamic request counts and bounded stage depth."""

load("//ic/ledare:single_cpu.bzl", "single_cpu_action")

def simulation_schedule(stages = 1, planning_batches = 1, timeout = 300):
    """Allocate workflow depth and preparation concurrency; each solve uses one CPU.

    Args:
      stages: Maximum number of result-dependent simulation stages.
      planning_batches: Single-CPU preparation actions per stage.
      timeout: Finite deadline in seconds for each preparation or solver action.

    Returns:
      Scheduling options for ledare_block's shared simulation pools.
    """
    for name, value in [("stages", stages), ("planning_batches", planning_batches), ("timeout", timeout)]:
        if type(value) != "int" or value < 1:
            fail("simulation_schedule.%s must be a positive integer" % name)
    return struct(stages = stages, planning_batches = planning_batches, timeout = timeout)

def _resources(_os, _inputs):
    return {"cpu": 1, "memory": 512}

def _solve(template_ctx, *, input_directories, output_directories, tools, additional_inputs, additional_params):
    for request in input_directories["requests"].children:
        output = template_ctx.declare_file(request.basename, directory = output_directories["results"])
        template_ctx.run(
            executable = tools["timeout"],
            tools = [tools["kernel"]],
            inputs = depset([request], transitive = [additional_inputs["models"]]),
            outputs = [output],
            arguments = [
                "--seconds=" + additional_params["timeout"],
                "--",
                tools["kernel"].executable.path,
                "--request=" + request.path,
                "--output=" + output.path,
                "--model-root=" + additional_params["model_root"],
                "--timeout=" + additional_params["timeout"],
            ],
            progress_message = "Simulating " + request.basename,
        )

def _pool_impl(ctx):
    previous = None
    results = []
    groups = {}

    # The last planning round consumes final results and requires Done; it
    # may not create a fifth simulation in a four-stage pool.
    for stage in range(ctx.attr.stages + 1):
        manifests = []
        requests = []
        for index in range(ctx.attr.planning_batches):
            prefix = ctx.label.name + "/stage_%d/batch_%d" % (stage, index)
            manifest = ctx.actions.declare_file(prefix + ".binpb")
            request_dir = ctx.actions.declare_directory(prefix + "_requests")
            args = list(ctx.attr.args) + [
                "--input-paths",
                "--parameters-file=" + ctx.file.parameters_file.path,
                "--simulation-plan-out=" + manifest.path,
                "--simulation-requests-out=" + request_dir.path,
                "--simulation-batch-index=" + str(index),
                "--simulation-batch-count=" + str(ctx.attr.planning_batches),
                "--simulation-stages=" + str(ctx.attr.stages),
            ]
            args.append("--requirements-file=" + ctx.file.requirements_file.path)
            inputs = ctx.files.parameters_file + ctx.files.requirements_file + ctx.files.extracted + ctx.files.lvs + ctx.files.circuit + results
            if ctx.file.extracted:
                args.append("--extracted=" + ctx.file.extracted.path)
            if ctx.file.lvs:
                args.append("--lvs=" + ctx.file.lvs.path)
            if ctx.file.circuit:
                args.append("--circuit=" + ctx.file.circuit.path)
            if previous:
                args.append("--simulation-previous=" + previous.path)
                inputs.append(previous)
            args += ["--simulation-results=" + result.path for result in results]
            if stage == ctx.attr.stages:
                args.append("--simulation-final")
            single_cpu_action(
                ctx,
                runner = ctx.attr.runner[DefaultInfo].files_to_run,
                args = args,
                inputs = inputs,
                outputs = [manifest, request_dir],
                timeout = ctx.attr.timeout,
                mnemonic = "LedarePlan",
            )
            manifests.append(manifest)
            requests.append(request_dir)
        merged = ctx.actions.declare_file(ctx.label.name + "/stage_%d.binpb" % stage)
        unique = ctx.actions.declare_directory(ctx.label.name + "/requests_%d" % stage)
        single_cpu_action(
            ctx,
            runner = ctx.attr._merge[DefaultInfo].files_to_run,
            args = ["--manifest=" + file.path for file in manifests] + ["--requests=" + file.path for file in requests] + ["--output=" + merged.path, "--requests-output=" + unique.path],
            inputs = manifests + requests,
            outputs = [merged, unique],
            timeout = ctx.attr.timeout,
            mnemonic = "LedareMerge",
        )
        previous = merged
        if stage < ctx.attr.stages:
            result = ctx.actions.declare_directory(ctx.label.name + "/results_%d" % stage)
            ctx.actions.map_directory(
                input_directories = {"requests": unique},
                output_directories = {"results": result},
                tools = {"kernel": ctx.attr._kernel[DefaultInfo].files_to_run, "timeout": ctx.attr._timeout[DefaultInfo].files_to_run},
                additional_inputs = {"models": ctx.attr.models[DefaultInfo].files},
                additional_params = {"model_root": ctx.file.model_root.dirname, "timeout": str(ctx.attr.timeout)},
                env = {"LEDARE_WORKERS": "1", "MKL_NUM_THREADS": "1", "OMP_NUM_THREADS": "1", "OPENBLAS_NUM_THREADS": "1"},
                resource_set = _resources,
                mnemonic = "LedareSimulate",
                implementation = _solve,
            )
            results.append(result)
            groups["results_%d" % stage] = depset([result])
    groups["manifest"] = depset([previous])
    return [DefaultInfo(files = depset([previous] + results)), OutputGroupInfo(**groups)]

simulation_pool = rule(
    implementation = _pool_impl,
    attrs = {
        "args": attr.string_list(),
        "circuit": attr.label(allow_single_file = True),
        "extracted": attr.label(allow_single_file = True),
        "lvs": attr.label(allow_single_file = True),
        "model_root": attr.label(allow_single_file = True, mandatory = True),
        "models": attr.label(mandatory = True),
        "parameters_file": attr.label(allow_single_file = True, mandatory = True),
        "planning_batches": attr.int(mandatory = True),
        # The block's requirements, which its spec's bench declarations may
        # read.
        "requirements_file": attr.label(allow_single_file = True, mandatory = True),
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        "stages": attr.int(mandatory = True),
        "timeout": attr.int(mandatory = True),
        "_kernel": attr.label(default = "//ic/ledare/sim:kernel", executable = True, cfg = "exec"),
        "_merge": attr.label(default = "//ic/ledare/spec:preparation_merge", executable = True, cfg = "exec"),
        "_timeout": attr.label(default = "//tools/python:timeout", executable = True, cfg = "exec"),
    },
)
