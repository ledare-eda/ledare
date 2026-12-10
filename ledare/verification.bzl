# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`ledare_verification`: a block's bench and the spec that its measurements
are held to, a target of its own, which a block names
(decisions/specs.md, "A block's bench and spec are data, ...")."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("@rules_python//python:py_info.bzl", "PyInfo")
load("@rules_python//python:py_library.bzl", "py_library")
load("//ledare:checked_quantities.bzl", "CHECK_QUANTITIES", "checked_quantities_action")
load("//ledare/spec/measurements:measurement.bzl", "LedareMeasurementInfo")
load("//ledare/spec/runner:runner.bzl", "LedareSpecDataInfo", "hooks_spec", "spec_data")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")
load("//tools/proto:descriptor_set.bzl", "descriptor_set")

visibility("public")

LedareVerificationInfo = provider(
    doc = """A verification, as a block's `name` reads it: its spec of data,
its hooks, the compiled data of the gradients that it assumes and the two
sets of Python that read it, apart.""",
    fields = {
        "data": "The spec of data's LedareSpecDataInfo (`name_data_spec`).",
        "hooks": "The File of its hooks, `name_hooks_spec.binpb`.",
        "label": "The verification's label, as a string.",
        "measurement_types": """The target of the measurement types'
libraries (`name_measurement_types`), which the sweep and a variant's run in
their process, and no program that reads the spec carries.""",
        "parameters_message": "The full name of the parameters message that the bench reads.",
        "process": """The compiled binary `ledare.spec.ProcessGradients`
File (`.binpb`) of the gradients across the die that its checks are given,
or None.""",
        "requirements_message": "The full name of the requirements message that the spec reads.",
        "spec_libraries": """The target of what imports the spec as a
class (`name_spec_deps`), which the programs that read the spec depend on.""",
    },
)

def _checked_gradients(ctx, src, out):
    """`src`, process gradients, checked into `out`.

    Its quantities held to their fields' kinds and dimensions, as a block's
    requirements' are, before a spec or a bench reads them, `process()`: a
    textproto compiled to `_<name>/unchecked.binpb`, a path of the target's
    own, which only the check reads, and a `.binpb` read as it is; the check
    writes `out`, the compiled bytes unchanged, once each quantity passes
    (`checked_quantities_action`).

    Args:
      ctx: The rule's context, with `_process_proto`,
        `_binary_proto_compiler` and `_check_quantities`.
      src: The gradients, a `.txtpb` or a `.binpb` that nothing checked.
      out: The File that the gradients' readers read, declared.
    """
    descriptor_sets = ctx.attr._process_proto[ProtoInfo].transitive_descriptor_sets
    compiled = src
    if src.extension == "txtpb":
        compiled = ctx.actions.declare_file("_%s/unchecked.binpb" % ctx.label.name)
        binary_proto_action(
            ctx,
            src = src,
            out = compiled,
            message = "ledare.spec.ProcessGradients",
            descriptor_sets = descriptor_sets,
        )
    checked_quantities_action(
        ctx,
        src = compiled,
        out = out,
        message = "ledare.spec.ProcessGradients",
        descriptor_sets = descriptor_sets,
        source = src.short_path,
    )

_GRADIENTS_ATTRS = {
    "_binary_proto_compiler": BINARY_PROTO_COMPILER,
    "_check_quantities": CHECK_QUANTITIES,
    "_process_proto": attr.label(
        default = Label("//ledare/spec:process_proto"),
        providers = [ProtoInfo],
    ),
}

def _process_gradients_impl(ctx):
    # The check's file at the public `<name>.binpb` of a textproto, and at a
    # path of the target's own of a `.binpb` given, so that a producer of
    # `<name>.binpb` itself never meets the check's output.
    src = ctx.file.src
    if src.extension == "txtpb":
        out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    else:
        out = ctx.actions.declare_file("_%s/checked.binpb" % ctx.label.name)
    _checked_gradients(ctx, src, out)
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

def _ledare_process_gradients_impl(ctx):
    out = ctx.actions.declare_file(ctx.attr.out)
    _checked_gradients(ctx, ctx.file.src, out)
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

ledare_process_gradients = rule(
    implementation = _ledare_process_gradients_impl,
    doc = """Process gradients, `src`, compiled and checked into `out`.

`src`, a `ledare.spec.ProcessGradients` textproto, is compiled as
`binary_proto` compiles it, to a path of the target's own, and the check of
its quantities' kinds and dimensions writes `out`, the same bytes, once each
quantity is of its field's kind and dimension, as `ledare_verification`'s
`process` is checked; gradients of another kind fail it. Its only output is
`out`, so that every reader of the target, a bench's own tool as a
verification, reads the checked gradients alone.
""",
    attrs = dict(_GRADIENTS_ATTRS, **{
        "out": attr.string(
            mandatory = True,
            doc = "The checked gradients' file name, as `process.binpb`.",
        ),
        "src": attr.label(
            allow_single_file = [".txtpb"],
            mandatory = True,
            doc = "The gradients, a `ledare.spec.ProcessGradients` textproto.",
        ),
    }),
)

# Compiles a verification's `ledare.spec.ProcessGradients` textproto to
# `<name>.binpb` (or takes an already-compiled `.binpb`, to `_<name>/
# checked.binpb`), once its quantities pass, declared only when `process` is
# given so verifications without it gain no extra dependencies.
_process_gradients = rule(
    implementation = _process_gradients_impl,
    attrs = dict(_GRADIENTS_ATTRS, **{
        "src": attr.label(allow_single_file = [".txtpb", ".binpb"], mandatory = True),
    }),
)

def _verification_impl(ctx):
    data = ctx.attr.spec_data[LedareSpecDataInfo]
    return [
        DefaultInfo(files = depset([data.file, ctx.file.hooks])),
        LedareVerificationInfo(
            data = data,
            hooks = ctx.file.hooks,
            label = str(ctx.label),
            measurement_types = ctx.attr.measurement_types,
            parameters_message = data.parameters_message,
            process = ctx.file.process,
            requirements_message = data.requirements_message,
            spec_libraries = ctx.attr.spec_libraries,
        ),
    ]

# A verification's `name`: its spec of data and its hooks, its compiled
# gradients data, and the two sets of Python that read it, in
# LedareVerificationInfo, which a block's `name` reads.
_verification = rule(
    implementation = _verification_impl,
    attrs = {
        "hooks": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "measurement_types": attr.label(mandatory = True, providers = [PyInfo]),
        "process": attr.label(allow_single_file = [".binpb"]),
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

def _ledare_verification_impl(name, visibility, bench, spec, measurements, parameters_message, requirements_message, process, deps, **kwargs):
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
    # a class, for the programs that read the spec; and the measurement
    # types' libraries, for the sweep and a variant's, which no program that
    # reads the spec carries.
    py_library(
        name = name + "_spec_deps",
        deps = [_DATA_SPEC],
        visibility = visibility,
        **kwargs
    )
    py_library(
        name = name + "_measurement_types",
        deps = [_library_of(found) for found in measurements],
        visibility = visibility,
        **kwargs
    )
    compiled_process = None
    if process:
        _process_gradients(
            name = name + "_process",
            src = process,
            visibility = visibility,
            **kwargs
        )
        compiled_process = ":" + name + "_process"
    _verification(
        name = name,
        spec_data = ":" + name + "_data_spec",
        hooks = ":" + name + "_hooks_spec",
        measurement_types = ":" + name + "_measurement_types",
        process = compiled_process,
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
    process = "//blocks:process.txtpb",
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
  spec of data, its hooks, its compiled gradients data, and its two sets
  of Python, in a provider of its own (`LedareVerificationInfo`).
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
* `name_process`: when `process` is given, the compiled binary
  `ledare.spec.ProcessGradients` file, which the check of its quantities'
  kinds and dimensions writes once each quantity is of its field's kind and
  dimension (ledare/checked_quantities.bzl): `name_process.binpb`, the
  bytes of the textproto compiled, or `_name_process/checked.binpb`, those
  of the `.binpb` given, so that a producer of `name_process.binpb` itself
  never meets it; a file of another kind fails it, and nothing reads it.
* `name_spec_deps`: what imports the spec as a class
  (ledare/spec/data_spec.py), which the programs that read the spec depend
  on.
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
            doc = "The `ledare.spec.ProcessGradients` textproto (`.txtpb`, compiled to binary) or compiled `.binpb` that states the gradients across the die that the spec assumes, as `//blocks:process.txtpb`, which the spec's expressions read (`process().threshold_gradient`, `process().current_factor_gradient`), each quantity of its field's kind and dimension, which `name_process` checks of either; None for none.",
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
