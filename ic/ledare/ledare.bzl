"""Bazel macros for Ledare blocks."""

load("@rules_python//python:py_library.bzl", "py_library")
load("@rules_python//python:py_test.bzl", "py_test")

_FRAMEWORK_DEPS = [
    "//ic/ledare:analysis",
    "//ic/ledare:units",
    "//ic/ledare/pdk",
    "//ic/ledare/proto:circuit_py_pb2",
    "//ic/ledare/proto:parameters_py_pb2",
    "//ic/ledare/proto:units_py_pb2",
    "//ic/ledare/schematic",
    "//ic/ledare/schematic:parts",
    "//ic/ledare/sim:simulator",
    "//ic/ledare/spec",
    "//tools/python:protobuf",
    "@pypi//numpy",
]

def _module(package, file):
    return package.replace("/", ".") + "." + file

def ledare_block(
        name,
        srcs,
        generator,
        spec,
        params,
        deps = [],
        size = "medium",
        shard_count = None,
        visibility = None):
    """An IC block: its code, and tests that check it against its spec.

    Creates:

    * `name`: a py_library of the block's code, for other blocks to use.
    * `name_<pdk>`: for each PDK in `params`, a test that builds the block for
      that PDK and checks it against the spec. It writes a SpecReport textproto
      to the test's undeclared outputs.
    * `name_purity`: a test that the block's code has no side effects.

    Args:
      name: Name of the block.
      srcs: The block's Python files: generator, bench and spec.
      generator: The schematic generator, as "module:function", where module
        is a file in this package without ".py", e.g. "inverter:inverter".
      spec: The spec class, as "module:Class", e.g. "inverter_spec:InverterSpec".
      params: Dict from PDK name (e.g. "sky130A") to the textproto with the
        block's parameters for that PDK.
      deps: Further dependencies, e.g. the block's params proto library and
        other blocks.
      size: Size of the spec tests.
      shard_count: Shards of each spec test; spec test methods are spread over
        them.
      visibility: Visibility of the library.
    """
    package = native.package_name()
    generator_module, _, generator_function = generator.partition(":")
    spec_module, _, spec_class = spec.partition(":")

    py_library(
        name = name,
        srcs = srcs,
        deps = deps + _FRAMEWORK_DEPS,
        visibility = visibility,
    )

    for pdk, params_file in params.items():
        py_test(
            name = name + "_" + pdk,
            size = size,
            shard_count = shard_count,
            main_module = "ic.ledare.spec.runner",
            args = [
                "--generator=" + _module(package, generator_module) + ":" + generator_function,
                "--spec=" + _module(package, spec_module) + ":" + spec_class,
                "--params=$(rlocationpath " + params_file + ")",
                "--pdk=" + pdk,
                "--block=//" + package + ":" + name,
            ],
            data = [params_file],
            deps = [
                ":" + name,
                "//ic/ledare/pdk:" + pdk,
                "//ic/ledare/spec:runner",
            ],
        )

    py_test(
        name = name + "_purity",
        size = "small",
        main_module = "ic.ledare.lint.purity",
        args = ["$(rootpaths " + src + ")" for src in srcs],
        data = srcs,
        deps = ["//ic/ledare/lint:purity"],
    )
