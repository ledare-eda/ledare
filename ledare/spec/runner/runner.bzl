# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A bench and spec as data, which the runner checks a block against.

`ledare_verification` (ledare/verification.bzl) bundles a block's bench and
spec in one file, `name_data_spec` (`spec_data`, a `DataSpec`), which the
sweep imports as a spec's class by the reference
`ledare.spec.data_spec:<the file's path>` (ledare/spec/data_spec.py); and
writes of it the spec's hooks, `name_hooks_spec` (`hooks_spec`), what the
class reads alone, which every other program that imports the class
imports. Each is an input of the programs that read it, and of no other
(decisions/specs.md, "A spec of data reaches only the actions that read
it, ..."). The runner (ledare/spec/runner) checks the block against it: the
block's spec checks' pools and reports (`spec_simulations` and
`spec_report` in ledare/spec/simulation.bzl and report.bzl) read its files
from the block's LedareBlockInfo, `spec_data`, this file's
LedareSpecDataInfo (decisions/specs.md, "The runner plans a spec check as
calls on its types' programs, ...").
"""

load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//ledare/spec/measurements:measurement.bzl", "LedareMeasurementInfo")

visibility("public")

LedareSpecDataInfo = provider(
    doc = """A bench and spec as data, and what reads them, which
LedareBlockInfo's `spec_data` holds for the runner's actions.""",
    fields = {
        "bench": "The File of the bench, `<block>.bench`.",
        "descriptors": """The File of the descriptors of the block's
messages and ledare.Condition's, a FileDescriptorSet.""",
        "file": """The File of them in one, a binary `DataSpec`, which a
program imports as a spec's class by the reference
`ledare.spec.data_spec:<its path in the runfiles>`.""",
        "parameters_message": "The full name of the block's parameters' message.",
        "requirements_message": "The full name of its requirements' message.",
        "spec": "The File of the spec, `<spec>.spec`.",
        "types": """The measurement types that the bench instantiates, each
its LedareMeasurementInfo, in their order.""",
    },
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
            "--parameters-type=" + ctx.attr.parameters_message,
            "--requirements-type=" + ctx.attr.requirements_message,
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
            parameters_message = ctx.attr.parameters_message,
            requirements_message = ctx.attr.requirements_message,
            spec = ctx.file.spec,
            types = types,
        ),
    ]

spec_data = rule(
    implementation = _spec_data_impl,
    doc = """A spec of data and what reads it, in one file, `<name>.binpb`
(a `ledare.spec.DataSpec`), whose reference
`ledare.spec.data_spec:<its path>` the sweep imports as a spec's class
(ledare/spec/data_spec.py), in its runfiles, and `hooks_spec` reads; and
the same files in LedareSpecDataInfo, which the runner's actions read.
`ledare_verification`'s `name_data_spec`.""",
    attrs = {
        "bench": attr.label(allow_single_file = [".bench"], mandatory = True),
        # The descriptors of the block's messages and ledare.Condition's.
        "descriptors": attr.label(allow_single_file = [".binpb"], mandatory = True),
        "parameters_message": attr.string(mandatory = True),
        "requirements_message": attr.string(mandatory = True),
        "spec": attr.label(allow_single_file = [".spec"], mandatory = True),
        # The measurement types that the bench instantiates.
        "types": attr.label_list(providers = [LedareMeasurementInfo]),
        "_writer": attr.label(
            default = "//ledare/spec:data_spec_writer",
            executable = True,
            cfg = "exec",
        ),
    },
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

hooks_spec = rule(
    implementation = _hooks_spec_impl,
    doc = """A spec of data's hooks, `<name>.binpb`, a `ledare.spec.DataSpec`
of what its class reads alone (ledare/spec/runner/hooks_spec.rs): the
spec's DC states, activities and reasons, the bench's fixtures that they
use and the formulas that those read, without docs, tests, measurements
or types, which every program that imports the class but the sweep reads
(decisions/specs.md, "A spec of data reaches only the actions that read
it, ..."). A program imports the spec's class of it as it imports the
whole spec's file. `ledare_verification`'s `name_hooks_spec`.""",
    attrs = {
        # The spec of data, `ledare_verification`'s `name_data_spec`.
        "data": attr.label(mandatory = True, providers = [LedareSpecDataInfo]),
        "_writer": attr.label(
            default = "//ledare/spec/runner:hooks_spec",
            executable = True,
            cfg = "exec",
        ),
    },
)
