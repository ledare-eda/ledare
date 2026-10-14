"""Bazel macros for Ledare blocks."""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("@rules_python//python:py_library.bzl", "py_library")
load("@rules_python//python:py_test.bzl", "py_test")

_FRAMEWORK_DEPS = [
    "//ic/ledare:analysis",
    "//ic/ledare:units",
    "//ic/ledare/pdk",
    "//ic/ledare/circuit:circuit_py_pb2",
    "//ic/ledare:parameters_py_pb2",
    "//ic/ledare:units_py_pb2",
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
        layout = None,
        known_postlayout_failures = {},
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

    With a layout generator, also for each PDK:

    * `name_<pdk>_layout`: the layout, `name_<pdk>.gds`, and the schematic's
      netlist that LVS compares it with, `name_<pdk>.spice`.
    * `name_<pdk>_drc` and `name_<pdk>_lvs`: tests that the layout passes DRC
      and LVS. They write a DrcReport or LvsReport textproto to the test's
      undeclared outputs.
    * `name_<pdk>_extraction`: the netlist extracted from the layout, with
      parasitic capacitances, `name_<pdk>_extracted.spice`.
    * `name_<pdk>_postlayout`: the spec test, with the extracted netlist as the
      block under test.
    * `name_<pdk>_gds`: the layout, for use outside the package. The targets
      above are private to the package, so this is the only way to use the
      layout elsewhere. If the block is known to fail post-layout on the PDK,
      building it fails with the reason.

    Args:
      name: Name of the block.
      srcs: The block's Python files: generator, bench and spec.
      generator: The schematic generator, as "module:function", where module
        is a file in this package without ".py", e.g. "inverter:inverter".
      spec: The spec class, as "module:Class", e.g. "inverter_spec:InverterSpec".
      layout: The layout generator, as "module:function", or None. Its file
        must be in `srcs`.
      known_postlayout_failures: Dict from PDK name to why the block is known
        to fail its spec post-layout on that PDK. Its `name_<pdk>_postlayout`
        test is tagged "manual", so that `bazel test //...` skips it until the
        design is fixed; it can still be run by name. Its `name_<pdk>_gds`
        fails to build, so that nothing can use the layout.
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
        deps = deps + _FRAMEWORK_DEPS + (["//ic/ledare/layout"] if layout else []),
        visibility = visibility,
    )

    for pdk in known_postlayout_failures:
        if not layout or pdk not in params:
            fail("known_postlayout_failures: %s has no layout on %s" % (name, pdk))
    if layout:
        _layout(name, package, layout, params, known_postlayout_failures)

    for pdk, params_file in params.items():
        runner_args = [
            "--generator=" + _module(package, generator_module) + ":" + generator_function,
            "--spec=" + _module(package, spec_module) + ":" + spec_class,
            "--params=$(rlocationpath " + params_file + ")",
            "--pdk=" + pdk,
            "--block=//" + package + ":" + name,
        ]
        runner_deps = [
            ":" + name,
            "//ic/ledare/pdk:" + pdk,
            "//ic/ledare/spec:runner",
        ]
        py_test(
            name = name + "_" + pdk,
            size = size,
            shard_count = shard_count,
            main_module = "ic.ledare.spec.runner",
            args = runner_args,
            data = [params_file],
            deps = runner_deps,
        )
        if layout:
            extracted = name + "_" + pdk + "_extracted.spice"
            py_test(
                name = name + "_" + pdk + "_postlayout",
                size = size,
                shard_count = shard_count,
                main_module = "ic.ledare.spec.runner",
                args = runner_args + ["--extracted=$(rlocationpath " + extracted + ")"],
                data = [params_file, extracted],
                deps = runner_deps,
                tags = ["manual"] if pdk in known_postlayout_failures else [],
            )

    py_test(
        name = name + "_purity",
        size = "small",
        main_module = "ic.ledare.lint.purity",
        args = ["$(rootpaths " + src + ")" for src in srcs],
        data = srcs,
        deps = ["//ic/ledare/lint:purity"],
    )

def _shell_quote(text):
    """`text` as one shell word in a genrule command."""
    return "'" + text.replace("'", "'\\''").replace("$", "$$") + "'"

def _layout(name, package, layout, params, known_postlayout_failures):
    # The layout's targets are private to the package: elsewhere, a layout is
    # only used through name_<pdk>_gds, which exists only if the block passes
    # its spec post-layout.
    private = ["//visibility:private"]
    layout_module, _, layout_function = layout.partition(":")
    generate = name + "_layout_generator"
    py_binary(
        name = generate,
        main_module = "ic.ledare.layout.generate",
        deps = [
            ":" + name,
            "//ic/ledare/layout:generate",
        ] + ["//ic/ledare/pdk:" + pdk + "_descriptor" for pdk in params],
        visibility = private,
    )
    for pdk, params_file in params.items():
        gds = name + "_" + pdk + ".gds"
        spice = name + "_" + pdk + ".spice"
        native.genrule(
            name = name + "_" + pdk + "_layout",
            srcs = [params_file],
            outs = [gds, spice],
            cmd = " ".join([
                "$(execpath :" + generate + ")",
                "--layout=" + _module(package, layout_module) + ":" + layout_function,
                "--params=$(execpath " + params_file + ")",
                "--pdk=" + pdk,
                "--gds=$(execpath " + gds + ")",
                "--spice=$(execpath " + spice + ")",
            ]),
            tools = [":" + generate],
            visibility = private,
        )
        native.genrule(
            name = name + "_" + pdk + "_extraction",
            srcs = [gds],
            outs = [name + "_" + pdk + "_extracted.spice"],
            cmd = " ".join([
                "$(execpath //ic/ledare/layout:extract)",
                "--gds=$<",
                "--pdk=" + pdk,
                "--magic=$(execpath @eda//:magic)",
                "--out=$@",
            ]),
            tools = [
                "//ic/ledare/layout:extract",
                "@eda//:magic",
            ],
            visibility = private,
        )
        if pdk in known_postlayout_failures:
            message = "%s is known to fail its spec post-layout on %s (%s), so its layout can't be used" % (
                name,
                pdk,
                known_postlayout_failures[pdk],
            )
            native.genrule(
                name = name + "_" + pdk + "_gds",
                outs = [name + "_" + pdk + "_unusable.gds"],
                cmd = "echo " + _shell_quote(message) + " >&2; exit 1",
                # Not built by `bazel build //...`, only by what needs it.
                tags = ["manual"],
            )
        else:
            native.filegroup(name = name + "_" + pdk + "_gds", srcs = [gds])
        tools = {
            "klayout": "//tools/klayout:strmrun",
            "magic": "@eda//:magic",
            "netgen": "@eda//:netgen",
        }
        for check, files in (("drc", [gds]), ("lvs", [gds, spice])):
            # DRC runs whichever of Magic and KLayout the PDK's descriptor
            # names.
            used = ["magic"] + (["klayout"] if check == "drc" else ["netgen"])
            py_test(
                name = name + "_" + pdk + "_" + check,
                size = "small",
                main_module = "ic.ledare.layout.check",
                args = [
                    check,
                    "--gds=$(rlocationpath " + gds + ")",
                    "--pdk=" + pdk,
                ] + (["--spice=$(rlocationpath " + spice + ")"] if check == "lvs" else []) + [
                    "--" + tool + "=$(rlocationpath " + tools[tool] + ")"
                    for tool in used
                ],
                data = files + [tools[tool] for tool in used],
                deps = [
                    "//ic/ledare/layout:check",
                    "//ic/ledare/pdk:" + pdk,
                ],
            )
