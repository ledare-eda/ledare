# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's bench and spec as data, which the runner checks it against.

A block whose spec is data names its files with `spec_of_data`, as its
`ledare_block`'s `spec`, and `ledare_block` bundles them in one file,
`name_data_spec` (`spec_data`, a `DataSpec`), which the sweep imports as a
spec's class by the reference `ledare.spec.data_spec:<the file's path>`
(ledare/spec/data_spec.py);
and writes of it the spec's hooks, `name_hooks_spec` (`hooks_spec`), what
the class reads alone, which every other program that imports the class
imports. Each is an input of the programs that read it, and of no other
(decisions/specs.md, "A spec of data reaches only the actions that read
it, ..."). The runner (ledare/spec/runner) checks the block against it: the
block's spec checks' pools and reports (`spec_simulations` and
`spec_report` in ledare/spec/simulation.bzl and report.bzl) read its files
from the block's LedareBlockInfo, `spec_data`, this file's
LedareSpecDataInfo (decisions/specs.md, "The runner plans a spec check as
calls on its types' programs, ...").
"""

load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//ledare/spec/measurements:measurement.bzl", "LedareMeasurementInfo")

visibility(INTERNAL)

LedareSpecDataInfo = provider(
    doc = """A block's bench and spec as data, and what reads them, which
LedareBlockInfo's `spec_data` holds for the runner's actions.""",
    fields = {
        "bench": "The File of the bench, `<block>.bench`.",
        "descriptors": """The File of the descriptors of the block's
messages and ledare.Condition's, a FileDescriptorSet.""",
        "file": """The File of them in one, a binary `DataSpec`, which a
program imports as a spec's class by the reference
`ledare.spec.data_spec:<its path in the runfiles>`.""",
        "parameters_type": "The full name of the block's parameters' message.",
        "requirements_type": "The full name of its requirements' message.",
        "spec": "The File of the spec, `<spec>.spec`.",
        "types": """The measurement types that the bench instantiates, each
its LedareMeasurementInfo, in their order.""",
    },
)

def spec_of_data(bench, spec, types, descriptors, parameters_type, requirements_type, process = None):
    """A block's spec as data, for `ledare_block`'s `spec`.

    Args:
      bench: The bench file, `<block>.bench`, in the block's package.
      spec: The spec file, `<spec>.spec`, in the block's package.
      types: The measurement types that the bench instantiates, each a
        `ledare_measurement`'s `name`, whose `name_library` a sweep imports.
      descriptors: The descriptor set of the block's messages and
        ledare.Condition's (`descriptor_set` of ledare/layout/stick).
      parameters_type: The full name of the block's parameters' message.
      requirements_type: The full name of its requirements' message.
      process: The py_library of the module that states the gradients
        across the die that every spec assumes, as `//blocks:process`,
        whose module is its package's path and its name, which the spec's
        expressions read (`process().threshold_gradient`); None for none.

    Returns:
      A struct of them, which `ledare_block` reads.
    """
    return struct(
        bench = bench,
        spec = spec,
        types = types,
        descriptors = descriptors,
        parameters_type = parameters_type,
        requirements_type = requirements_type,
        process = process,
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
    return [
        DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out])),
        LedareSpecDataInfo(
            bench = ctx.file.bench,
            descriptors = ctx.file.descriptors,
            file = out,
            parameters_type = ctx.attr.parameters_type,
            requirements_type = ctx.attr.requirements_type,
            spec = ctx.file.spec,
            types = types,
        ),
    ]

_spec_data = rule(
    implementation = _spec_data_impl,
    doc = """A spec of data and what reads it, in one file, `<name>.binpb`
(a `ledare.spec.DataSpec`), whose reference
`ledare.spec.data_spec:<its path>` the sweep imports as a spec's class
(ledare/spec/data_spec.py), in its runfiles, and `hooks_spec` reads; and
the same files in LedareSpecDataInfo, which the runner's actions read.""",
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

def spec_data(name, data, visibility = None):
    """A block's spec of data in one file, `name.binpb`, which a sweep reads.

    The sweep imports its spec's class by the reference
    `ledare.spec.data_spec:<the file's path in the runfiles>`, as a Python
    spec's by `module:Class` (ledare/spec/data_spec.py); every other
    program that imports the class imports its hooks' (`hooks_spec`).

    Args:
      name: The file's target, `ledare_block`'s `name_data_spec`.
      data: The block's `spec_of_data`.
      visibility: The target's visibility.
    """
    _spec_data(
        name = name,
        bench = data.bench,
        descriptors = data.descriptors,
        parameters_type = data.parameters_type,
        requirements_type = data.requirements_type,
        spec = data.spec,
        types = data.types,
        visibility = visibility,
    )

def _hooks_spec_impl(ctx):
    data = ctx.attr.data[LedareSpecDataInfo]
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr._writer[DefaultInfo].files_to_run,
        args = ["--data=" + data.file.path, "--out=" + out.path],
        inputs = [data.file],
        outputs = [out],
        mnemonic = "LedareHooksSpec",
        progress_message = "Writing the hooks of the spec of data %{label}",
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

_hooks_spec = rule(
    implementation = _hooks_spec_impl,
    doc = """A spec of data's hooks, `<name>.binpb`, a `ledare.spec.DataSpec`
of what its class reads alone (ledare/spec/runner/hooks_spec.rs): the
spec's DC states, activities and reasons, the bench's fixtures that they
use and the formulas that those read, without docs, tests, measurements
or types, which every program that imports the class but the sweep reads
(decisions/specs.md, "A spec of data reaches only the actions that read
it, ...").""",
    attrs = {
        # The block's spec of data, `name_data_spec`.
        "data": attr.label(mandatory = True, providers = [LedareSpecDataInfo]),
        "_writer": attr.label(
            default = "//ledare/spec/runner:hooks_spec",
            executable = True,
            cfg = "exec",
        ),
    },
)

def hooks_spec(name, data, visibility = None):
    """A spec of data's hooks in one file, `name.binpb`, of its class.

    A program imports the spec's class of it as it imports the whole
    spec's file.

    Args:
      name: The file's target, `ledare_block`'s `name_hooks_spec`.
      data: The block's `name_data_spec`.
      visibility: The target's visibility.
    """
    _hooks_spec(name = name, data = data, visibility = visibility)
