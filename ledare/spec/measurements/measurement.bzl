# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`ledare_measurement`: a measurement type, a program of its own.

A type is the Python that a kind of measurement needs, with its schemas,
protos whose quantities state their dimensions; a block's writer declares
one in the block's package as Ledare declares its own
(docs/measurement_types.md; decisions/specs.md, "A measurement type is a
program of its own, ...").
"""

load("@protobuf//bazel:py_proto_library.bzl", "py_proto_library")
load("@rules_python//python:py_binary.bzl", "py_binary")
load("@rules_python//python:py_info.bzl", "PyInfo")
load("@rules_python//python:py_library.bzl", "py_library")
load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load("//ledare:single_cpu.bzl", "SINGLE_CPU_ENV", "single_cpu_action")

visibility("public")

LedareMeasurementInfo = provider(
    doc = """A measurement type, as a bench names it in its `deps`: what
the format's type checker and the runner read of it before anything
simulates, and the program that answers its calls.""",
    fields = {
        "description": """The File of its description, a binary
`ledare.measurements.Description` (description.proto): its parameters' and
result's messages' full names and their files, whether it searches and in
how many stages at most, and its roles.""",
        "module": """The module that defines it, "blocks.ota.measurements.amplifier_swing",
whose attribute of its description's `type` is its class, which a sweep
answers its calls through in process (`program.respond`).""",
        "name": """Its name, as a bench calls it: `ledare_measurement`'s
`name`, "open_loop_response".""",
        "program": """Its program's FilesToRunProvider, in the exec
configuration, which reads `--requests` and writes `--responses`.""",
    },
)

def _description_impl(ctx):
    output = ctx.actions.declare_file(ctx.label.name + ".binpb")
    program = ctx.attr.program[DefaultInfo].files_to_run
    single_cpu_action(
        ctx,
        program,
        args = ["--describe=" + output.path],
        inputs = [],
        outputs = [output],
        mnemonic = "LedareMeasurementDescription",
        progress_message = "Describing the measurement type %{label}",
    )
    return [
        DefaultInfo(files = depset([output])),
        LedareMeasurementInfo(
            description = output,
            module = ctx.attr.module,
            name = ctx.attr.type_name,
            program = program,
        ),
    ]

_description = rule(
    implementation = _description_impl,
    doc = "A measurement type's description, which its program writes.",
    attrs = {
        "module": attr.string(
            doc = "The module that defines the type.",
            mandatory = True,
        ),
        "program": attr.label(
            doc = "The type's program.",
            executable = True,
            cfg = "exec",
            mandatory = True,
        ),
        "type_name": attr.string(
            doc = "The type's name, as a bench calls it.",
            mandatory = True,
        ),
    },
)

# The packages of Ledare's framework, its tools and third parties' code: of
# a target in them, a type's purity test checks no source, but a test-only
# one's, a test's fixture, which stands for an application's code.
_FRAMEWORK = ["ledare", "third_party", "tools"]

_ApplicationSourcesInfo = provider(
    doc = """The application's Python sources that a target is, or carries in
its runfiles, through its deps and its data.""",
    fields = {"files": "A depset of the source .py Files."},
)

def _application(target, ctx):
    """Whether `target` is an application's.

    It is if it is of the main repository, outside the framework's
    packages, or a test-only target in them."""
    label = target.label
    if label.workspace_name:
        return False
    framework = [p for p in _FRAMEWORK if label.package == p or label.package.startswith(p + "/")]
    return not framework or getattr(ctx.rule.attr, "testonly", False)

def _python(files):
    """Of `files`, the Python sources of the main repository."""
    return [
        f
        for f in files
        if f.is_source and f.extension == "py" and not f.owner.workspace_name
    ]

def _application_sources_impl(target, ctx):
    if not _application(target, ctx):
        return [_ApplicationSourcesInfo(files = depset())]

    # Its data's files, as a filegroup's or a library's that it names, which
    # its runfiles carry, and a Python rule's or a filegroup's own sources.
    own = _python(getattr(ctx.rule.files, "data", []))
    if PyInfo in target or ctx.rule.kind == "filegroup":
        own += _python(getattr(ctx.rule.files, "srcs", []))
    return [_ApplicationSourcesInfo(files = depset(own, transitive = [
        dep[_ApplicationSourcesInfo].files
        for name in ("deps", "data")
        for dep in getattr(ctx.rule.attr, name, [])
        if _ApplicationSourcesInfo in dep
    ]))]

_application_sources = aspect(
    implementation = _application_sources_impl,
    doc = """The application's Python sources that a target is, and that it
carries through `deps` and `data`, a filegroup's among them: no generated
module, as a schema's, nothing of the framework's, which never depends on
an application's, and nothing of an external repository, which the check
trusts.""",
    attr_aspects = ["deps", "data"],
)

def _purity_sources_impl(ctx):
    files = depset(ctx.files.modules, transitive = [
        dep[_ApplicationSourcesInfo].files
        for dep in ctx.attr.deps
    ])
    return [DefaultInfo(files = files, runfiles = ctx.runfiles(transitive_files = files))]

_purity_sources = rule(
    implementation = _purity_sources_impl,
    doc = """The sources that a type's purity test checks: its own modules,
and every application's Python source that they depend on.""",
    attrs = {
        "deps": attr.label_list(aspects = [_application_sources]),
        # Not `srcs`, which the pdk_names aspect reads of Python's rules
        # alone: the type's library holds them, which it reads.
        "modules": attr.label_list(allow_files = [".py"]),
    },
)

# Ledare's macros' package, whose `ledare_verification` (ledare/
# verification.bzl), a symbolic macro, names a type's `name_library` by a
# label that it derives from the type's, which Bazel checks from there: a
# Label, so that it is Ledare's package in a project that uses Ledare as a
# module, not the project's own `//ledare` (decisions/blocks.md, "Block
# macros bind their own dependencies in Ledare's repository").
_LEDARE_MACROS = str(Label("//ledare:__pkg__"))

def _library_visibility(visibility):
    """A type's `name_library`'s visibility, with Ledare's macros' package.

    Args:
      visibility: The type's stated visibility, or None for the package's
        default.

    Returns:
      The visibility of `name_library`.
    """
    stated = visibility if visibility != None else native.package_default_visibility()
    stated = [str(found) for found in stated]
    if "//visibility:public" in stated:
        return ["//visibility:public"]
    return [found for found in stated if found != "//visibility:private"] + [_LEDARE_MACROS]

_MEASUREMENTS_API = Label("//ledare/spec/measurements")
_PURITY = Label("//ledare/lint:purity")

def ledare_measurement(name, src, parameters, result, srcs = [], deps = [], visibility = None, testonly = False, tags = []):
    """A measurement type: its program, its description and its tests.

    Makes:

    * `name_program`, the type's program, which serves calls on instances
      of its type, every instance's in an action, reading a file of
      requests and writing their responses
      (ledare/spec/measurements/program.py);
    * `name_description`, which writes the type's description at build
      time, the program run with `--describe`, and gives it with the
      program as a LedareMeasurementInfo, and `name`, the same, by which a
      bench names the type in its `deps`;
    * `name_library`, its modules, which a test imports, and `name_py_pb2`,
      its schemas' Python;
    * `name_purity`, the test that its modules, and every application's
      Python source that they depend on, have no side effects, as a block's
      code has none, but the framework's entry point that a type's module
      calls last, `program.serve`: of `deps`, every source of a target
      outside Ledare's framework, its tools and third parties' code, and of
      a test-only target in them, a test's fixture
      (`name_purity_sources`).

    Args:
      name: The type's name, in snake case: "open_loop_response".
      src: Its module, which defines the type and ends with
        `if __name__ == "__main__": program.serve(TheType())`.
      parameters: The proto_library of its parameters message, whose role
        fields are its interface.
      result: The proto_library of its result message: `parameters`'s, or
        another.
      srcs: Its other modules, which `src` imports, of its own.
      deps: The libraries that its modules import.
      visibility: The targets' visibility.
      testonly: Whether its targets are a test's alone.
      tags: Its targets' tags.
    """
    protos = [parameters] if parameters == result else [parameters, result]
    py_proto_library(
        name = name + "_py_pb2",
        testonly = testonly,
        tags = tags,
        visibility = visibility,
        deps = protos,
    )
    library_deps = [
        ":" + name + "_py_pb2",
        _MEASUREMENTS_API,
    ] + deps
    py_library(
        name = name + "_library",
        srcs = [src] + srcs,
        testonly = testonly,
        tags = tags,
        visibility = _library_visibility(visibility),
        deps = library_deps,
    )
    py_binary(
        python_version = PYTHON_VERSION,
        name = name + "_program",
        srcs = [src] + srcs,
        main = src,
        testonly = testonly,
        tags = tags,
        visibility = visibility,
        deps = library_deps,
    )
    _description(
        name = name + "_description",
        module = (native.package_name() + "/" + src.removesuffix(".py")).replace("/", "."),
        program = ":" + name + "_program",
        type_name = name,
        testonly = testonly,
        tags = tags,
        visibility = visibility,
    )
    native.alias(
        name = name,
        actual = ":" + name + "_description",
        testonly = testonly,
        tags = tags,
        visibility = visibility,
    )
    _purity_sources(
        name = name + "_purity_sources",
        modules = [src] + srcs,
        testonly = testonly,
        tags = tags,
        visibility = visibility,
        deps = deps,
    )
    py_test(
        python_version = PYTHON_VERSION,
        name = name + "_purity",
        size = "small",
        main_module = "ledare.lint.purity",
        args = [
            "--measurement",
            "--package=" + native.package_name(),
            "$(rootpaths :" + name + "_purity_sources)",
        ],
        data = [":" + name + "_purity_sources"],
        env = SINGLE_CPU_ENV,
        tags = tags + ["ledare_check_purity"],
        deps = [_PURITY],
    )
