# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`ledare_verification`: a block's bench and the spec that its measurements
are held to, a target of its own, which a block names
(decisions/specs.md, "A block's bench and spec are data, ...")."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("@rules_python//python:py_info.bzl", "PyInfo")
load("@rules_python//python:py_library.bzl", "py_library")
load("//ledare/spec/measurements:measurement.bzl", "LedareMeasurementInfo")
load("//ledare/spec/runner:runner.bzl", "LedareSpecDataInfo", "hooks_spec", "spec_data")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")
load("//tools/proto:descriptor_set.bzl", "descriptor_set")

visibility("public")

LedareVerificationInfo = provider(
    doc = """A verification, as a block's `name` reads it: its spec of data,
its hooks, the module and compiled data of the gradients that it assumes
and the two sets of Python that read it, apart.""",
    fields = {
        "data": "The spec of data's LedareSpecDataInfo (`name_data_spec`).",
        "hooks": "The File of its hooks, `name_hooks_spec.binpb`.",
        "label": "The verification's label, as a string.",
        "measurement_types": """The target of the measurement types'
libraries (`name_measurement_types`), which the sweep and a variant's run in
their process, and no program that reads the spec carries.""",
        "parameters_message": "The full name of the parameters message that the bench reads.",
        "process": """The module of the gradients across the die that its
checks are given, as "blocks.process", or None.""",
        "process_data": """The compiled binary `ledare.spec.ProcessGradients`
File (`.binpb`) of the gradients across the die that its checks are given,
or None. Transitional during step 1 of
docs/proposals/block_under_test_in_rust.md beside `process` and
`process_library`; in step 2 `process` itself names the data file.""",
        "process_library": "The target of that module's library, or None.",
        "requirements_message": "The full name of the requirements message that the spec reads.",
        "spec_libraries": """The target of what imports the spec as a
class, with the gradients' module (`name_spec_deps`), which the programs
that read the spec depend on.""",
    },
)

def _process_gradients_impl(ctx):
    src = ctx.file.src
    if src.extension != "txtpb":
        return [DefaultInfo(files = depset([src]), runfiles = ctx.runfiles(files = [src]))]
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    binary_proto_action(
        ctx,
        src = src,
        out = out,
        message = "ledare.spec.ProcessGradients",
        descriptor_sets = ctx.attr._process_proto[ProtoInfo].transitive_descriptor_sets,
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# Compiles a verification's `ledare.spec.ProcessGradients` textproto to
# `<name>.binpb` (or passes an already-compiled `.binpb` through), declared
# only when `process_data` is given so verifications without it gain no extra
# dependencies.
_process_gradients = rule(
    implementation = _process_gradients_impl,
    attrs = {
        "src": attr.label(allow_single_file = [".txtpb", ".binpb"], mandatory = True),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_process_proto": attr.label(
            default = Label("//ledare/spec:process_proto"),
            providers = [ProtoInfo],
        ),
    },
)

def _verification_impl(ctx):
    data = ctx.attr.spec_data[LedareSpecDataInfo]
    if bool(ctx.attr.process) != bool(ctx.attr.process_module):
        fail("%s: `process` and `process_module` come together" % ctx.label)
    if ctx.attr.process_data and not ctx.attr.process:
        fail("%s: `process_data` requires `process` during step 1" % ctx.label)
    return [
        DefaultInfo(files = depset([data.file, ctx.file.hooks])),
        LedareVerificationInfo(
            data = data,
            hooks = ctx.file.hooks,
            label = str(ctx.label),
            measurement_types = ctx.attr.measurement_types,
            parameters_message = data.parameters_message,
            process = ctx.attr.process_module or None,
            process_data = ctx.file.process_data,
            process_library = ctx.attr.process,
            requirements_message = data.requirements_message,
            spec_libraries = ctx.attr.spec_libraries,
        ),
    ]

# A verification's `name`: its spec of data and its hooks, and the two
# sets of Python that read it, in LedareVerificationInfo, which a block's
# `name` reads.
_verification = rule(
    implementation = _verification_impl,
    attrs = {
        "hooks": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "measurement_types": attr.label(mandatory = True, providers = [PyInfo]),
        "process": attr.label(providers = [PyInfo]),
        "process_data": attr.label(allow_single_file = [".binpb"]),
        # The module of `process`, from its label as the BUILD file wrote
        # it, not from the target that an alias resolves to
        # (`_process_module`).
        "process_module": attr.string(),
        # The spec of data, `name_data_spec`: named as the parameters view's
        # aspects follow it to the descriptors' protos (ledare.bzl,
        # `_proto_sources`).
        "spec_data": attr.label(mandatory = True, providers = [LedareSpecDataInfo]),
        "spec_libraries": attr.label(mandatory = True, providers = [PyInfo]),
    },
)

# The proto of ledare.Condition, which every verification's descriptors hold.
_MEASUREMENT_PROTO = Label("//ledare/spec:measurement_proto")

# What imports a spec of data as a spec's class (ledare/spec/data_spec.py).
_DATA_SPEC = Label("//ledare/spec:data_spec")

def _library_of(measurement):
    """The label of a measurement type's `name_library`, its code."""
    return measurement.same_package_label(measurement.name + "_library")

def _process_module(process):
    """The module of the gradients' library `process`, as its label names it.

    Its package's path and its name, as the BUILD file wrote the label, so
    that an alias named for the module, `:gradients` of a library whose
    file is `gradients.py`, names that module, where the target that it
    resolves to would name its own.

    Args:
      process: The Label of `ledare_verification`'s `process`, or None.

    Returns:
      The module's name, as "blocks.process", or "" for none.
    """
    if not process:
        return ""
    return (process.package + "/" + process.name).replace("/", ".")

def _ledare_verification_impl(name, visibility, bench, spec, measurements, parameters_message, requirements_message, process, process_data, deps, **kwargs):
    # The descriptors of the messages that the bench and the spec read, and
    # the condition's, in the order of `deps`, which the spec of data holds.
    descriptor_set(
        name = name + "_descriptors",
        deps = deps + ([] if _MEASUREMENT_PROTO in deps else [_MEASUREMENT_PROTO]),
        visibility = visibility,
        **kwargs
    )
    spec_data(
        name = name + "_data_spec",
        bench = bench,
        descriptors = ":" + name + "_descriptors",
        parameters_message = parameters_message,
        requirements_message = requirements_message,
        spec = spec,
        types = measurements,
        visibility = visibility,
        **kwargs
    )
    hooks_spec(
        name = name + "_hooks_spec",
        data = ":" + name + "_data_spec",
        visibility = visibility,
        **kwargs
    )

    # Its two sets of Python, apart (decisions/specs.md, "A spec of data
    # reaches only the actions that read it, ..."): what imports the spec as
    # a class, with the gradients' module, for the programs that read the
    # spec; and the measurement types' libraries, for the sweep and a
    # variant's, which no program that reads the spec carries.
    py_library(
        name = name + "_spec_deps",
        deps = [_DATA_SPEC] + ([process] if process else []),
        visibility = visibility,
        **kwargs
    )
    py_library(
        name = name + "_measurement_types",
        deps = [_library_of(found) for found in measurements],
        visibility = visibility,
        **kwargs
    )
    compiled_process_data = None
    if process_data:
        _process_gradients(
            name = name + "_process_data",
            src = process_data,
            visibility = visibility,
            **kwargs
        )
        compiled_process_data = ":" + name + "_process_data"
    _verification(
        name = name,
        spec_data = ":" + name + "_data_spec",
        hooks = ":" + name + "_hooks_spec",
        measurement_types = ":" + name + "_measurement_types",
        process = process,
        process_data = compiled_process_data,
        process_module = _process_module(process),
        spec_libraries = ":" + name + "_spec_deps",
        visibility = visibility,
        **kwargs
    )

ledare_verification = macro(
    doc = """A block's verification: its bench and the spec that its
measurements are held to, with the measurement types that the bench
instantiates, which the runner checks the block against (docs/
bench_format.md):

```python
ledare_verification(
    name = "ota_low_offset_verification",
    bench = "ota.bench",
    spec = "ota_low_offset.spec",
    measurements = _MEASUREMENTS,
    parameters_message = "blocks.ota.OtaParameters",
    requirements_message = "blocks.ota.OtaLowOffsetRequirements",
    process = "//blocks:process",
    deps = [":ota_proto"],
)

ledare_block(name = "ota_low_offset", verification = ":ota_low_offset_verification", ...)
```

A bench held to two specs is two verifications; blocks that share both name
one. It stands without a block, as a fixture's spec does. It can't depend on
the block that names it, so it states the parameters message itself, and the
block's `name` fails to build where it isn't the block's own. The values of
the requirements are each block's and variant's, in their files; the
verification gives their message.

Makes:

* `name`: the verification, which a block's `verification` names: its
  spec of data and its hooks, and its two sets of Python, in a provider of
  its own (`LedareVerificationInfo`).
* `name_descriptors`: the descriptor set of the protos of `deps` and of
  ledare.Condition's, `name_descriptors.binpb`, which the spec of data holds
  and the requirements are read by.
* `name_data_spec`: the bench and the spec in one file,
  `name_data_spec.binpb` (a `DataSpec`, ledare/spec/runner/runner.bzl),
  which the runner's actions read, and the sweep imports as a spec's class
  by the reference `ledare.spec.data_spec:<its path in the runfiles>`.
* `name_hooks_spec`: its hooks, `name_hooks_spec.binpb`, what the spec's
  class reads alone, which every other program that imports the class
  imports, as an input of its own.
* `name_spec_deps`: what imports the spec as a class
  (ledare/spec/data_spec.py) and `process`, which the programs that read
  the spec depend on.
* `name_measurement_types`: the libraries of `measurements`, which a
  block's sweep and its variants' run in their process, and no program that
  reads the spec carries; a block's `name_measurement_types` forwards it.

"Spec" keeps its narrow meaning: the `.spec` file, a spec check (a run of
the verification on a process, before layout or after it) and the
`<block>_spec_tests` suites.""",
    implementation = _ledare_verification_impl,
    inherit_attrs = "common",
    attrs = {
        "bench": attr.label(
            doc = "The bench, `<block>.bench`.",
            allow_single_file = [".bench"],
            mandatory = True,
            configurable = False,
        ),
        "deps": attr.label_list(
            doc = "The `proto_library` targets of every message that the bench and the spec read, the parameters' and the requirements' among them; ledare.Condition's is added.",
            providers = [ProtoInfo],
            mandatory = True,
            configurable = False,
        ),
        "measurements": attr.label_list(
            doc = "The measurement types that the bench instantiates, each a `ledare_measurement`'s `name`, in the bench's order; none for a spec that measures nothing.",
            providers = [LedareMeasurementInfo],
            configurable = False,
        ),
        "parameters_message": attr.string(
            doc = "The full name of the parameters message of the block that it verifies, as the block's `parameters_message`.",
            mandatory = True,
            configurable = False,
        ),
        "process": attr.label(
            doc = "The `py_library` of the module that states the gradients across the die that the spec assumes, as `//blocks:process`, whose module is its package's path and its name, which the spec's expressions read (`process().threshold_gradient`); None for none.",
            providers = [PyInfo],
            configurable = False,
        ),
        "process_data": attr.label(
            doc = "Internal transitional attribute for step 1 of docs/proposals/block_under_test_in_rust.md: the `ledare.spec.ProcessGradients` textproto (`.txtpb`, compiled to binary) or compiled `.binpb` beside `process`, which reaches a spec check's pool via `LedareVerificationInfo.process_data` and `LedareBlockInfo.process_data`. In step 2 `process` itself names the `.txtpb` data file and this attribute is removed. None for none.",
            allow_single_file = [".txtpb", ".binpb"],
            configurable = False,
        ),
        "requirements_message": attr.string(
            doc = "The full name of the requirements message that the spec reads, whose values each block and variant states in its `requirements_files`.",
            mandatory = True,
            configurable = False,
        ),
        "spec": attr.label(
            doc = "The spec, `<spec>.spec`.",
            allow_single_file = [".spec"],
            mandatory = True,
            configurable = False,
        ),
    },
)
