"""A spec check of a bench and a spec as data, planned by the runner.

The runner (ledare/spec/runner) plans a spec check as calls on its types'
programs (decisions/specs.md, "The runner plans a spec check as calls on
its types' programs, ..."): a Python program of the framework's writes what
only Python builds of the block (ledare/spec/dut), the runner writes each
type's calls from the bench, the spec and that, and each type's program
answers its calls in an action of its own. Simulating what they plan,
extracting and the report come in later steps (proposals/measurements.md,
step 5).
"""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("//ledare:block_info.bzl", "LedareBlockInfo", "check_process")
load("//ledare:listing.bzl", "estimate_arguments", "estimates_of")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//ledare:users.bzl", "USERS")
load("//ledare/layout:layout.bzl", "LedareLayoutInfo")
load("//ledare/spec:simulation.bzl", "spec_cells")
load("//ledare/spec/measurements:measurement.bzl", "LedareMeasurementInfo")

visibility(USERS)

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
        ) + ["--out=" + block.path],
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
    responses = []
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
        responses.append(answered)
    return [
        DefaultInfo(files = depset(responses)),
        OutputGroupInfo(
            block_under_test = depset([block]),
            requests = depset(requests.values()),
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
        tags = []):
    """The runner's plan of a spec check of a bench and a spec as data.

    Makes `name`, the plan (`_spec_plan`), and `name_block_under_test`, the
    program that writes what only Python builds of the block
    (ledare/spec/dut/dut.py), which imports the block's code without its
    layout's, the PDK's descriptor and Ledare's estimates on it, as a
    Python check's planner does. Both are test-only, as a check's are.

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
      tags: The targets' tags.
    """
    dut = name + "_block_under_test"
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
        ],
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
        requirements_type = requirements_type,
        spec = spec,
        tags = tags,
        types = types,
    )
