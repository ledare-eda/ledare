"""Bazel macros for Ledare blocks."""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("@rules_python//python:py_library.bzl", "py_library")
load("@rules_python//python:py_test.bzl", "py_test")
load("//ic/ledare/layout:calibration.bzl", "calibration_batch", "calibration_plan")
load("//ic/ledare/spec:gradient_cases.bzl", "GRADIENT_CASES")
load("//ic/ledare/spec:measurement.bzl", "measurement_batch")
load(":parallel.bzl", "parallel_py_test")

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

def _unusable_impl(ctx):
    fail(ctx.attr.reason)

# A target that fails to build when it is analysed, i.e. when anything that
# is built depends on it, saying why. Tag it "manual", so that `//...` skips it.
_unusable = rule(
    implementation = _unusable_impl,
    attrs = {"reason": attr.string(mandatory = True)},
)

# What a block's own tests draw its layout from: for the matching tests of
# the blocks that place it, which leave to its own test what the cell that
# that test draws falls short of by itself (see ic/ledare/layout/matching.py).
_BlockParamsInfo = provider(
    doc = "A block's layout generator and its parameter file on each PDK.",
    fields = {
        "layout": "The layout generator, module:function.",
        "params": "Dict from PDK name to the parameter file (a File).",
    },
)

def _block_params_impl(ctx):
    # No files or runfiles: the block's library carries this as data, and the
    # runfiles of what uses the library stay as they are. A matching test
    # that needs the parameter files gets them from _matching_tested.
    return [
        DefaultInfo(),
        _BlockParamsInfo(
            layout = ctx.attr.layout,
            params = {pdk: target.files.to_list()[0] for pdk, target in ctx.attr.params.items()},
        ),
    ]

_block_params = rule(
    implementation = _block_params_impl,
    attrs = {
        "layout": attr.string(mandatory = True),
        "params": attr.string_keyed_label_dict(allow_files = [".textproto"]),
    },
)

_DependedOnInfo = provider(
    doc = "The blocks that a target depends on, by their _BlockParamsInfo.",
    fields = {"blocks": "Depset of (layout, PDK, parameter File) tuples."},
)

def _depended_on_impl(target, ctx):
    direct = []
    if _BlockParamsInfo in target:
        info = target[_BlockParamsInfo]
        direct = [(info.layout, pdk, file) for pdk, file in info.params.items()]
    transitive = []
    for attribute in ("deps", "data"):
        value = getattr(ctx.rule.attr, attribute, [])
        if type(value) == "list":
            transitive += [dep[_DependedOnInfo].blocks for dep in value if _DependedOnInfo in dep]
    return [_DependedOnInfo(blocks = depset(direct, transitive = transitive))]

# Gathers the _BlockParamsInfo of every block in a library's dependencies.
_depended_on = aspect(
    implementation = _depended_on_impl,
    attr_aspects = ["deps", "data"],
)

def _rlocationpath(ctx, file):
    """`file`'s path in the runfiles, as `$(rlocationpath)` gives it."""
    if file.short_path.startswith("../"):
        return file.short_path[len("../"):]
    return ctx.workspace_name + "/" + file.short_path

def _matching_tested_impl(ctx):
    blocks = depset(transitive = [dep[_DependedOnInfo].blocks for dep in ctx.attr.deps])
    found = [(layout, file) for layout, pdk, file in blocks.to_list() if pdk == ctx.attr.pdk]
    args = ctx.actions.declare_file(ctx.label.name + ".args")
    ctx.actions.write(args, "".join([
        "--tested=%s|%s\n" % (layout, _rlocationpath(ctx, file))
        for layout, file in found
    ]))
    return [DefaultInfo(
        files = depset([args]),
        runfiles = ctx.runfiles(files = [args] + [file for _, file in found]),
    )]

# The matching test's `--tested` arguments, a file of them: the layout and
# parameter file on the PDK of every block that `deps` depend on, whose own
# tests draw them. With the parameter files in its runfiles.
_matching_tested = rule(
    implementation = _matching_tested_impl,
    attrs = {
        "deps": attr.label_list(aspects = [_depended_on]),
        "pdk": attr.string(mandatory = True),
    },
)

def spec_test(shard_count = 1, workers = None, size = None, batches = None, batch_timeout = None):
    """Scheduling for one method in ledare_block's test_schedule.

    Independent method/condition cases use `shard_count` Bazel actions.
    A method's indivisible Monte Carlo or gradient calculation can use
    `workers` CPUs, reserved per shard, without changing its statistic.

    Args:
      shard_count: Positive number of Bazel shards for this method's conditions.
      workers: Optional positive worker limit and CPU reservation for each shard
        (default one). Without batches, an explicit value also selects in-process
        execution of declared measurements, including workers=1 for serial work.
      size: Optional test size, overriding the block's timeout and memory estimate.
      batches: Optional number of single-CPU measurement actions,
        across all this method's conditions. Requires an explicit MonteCarlo or Gradients
        plan on the method and workers=1. No upper limit of eight.
      batch_timeout: Seconds per measurement action; defaults to the test size's
        usual timeout. Independent of the final check's timeout.

    Returns:
      Scheduling options for one entry in ledare_block's test_schedule.
    """
    if type(shard_count) != "int" or shard_count < 1:
        fail("spec_test.shard_count must be a positive integer")
    inline_measurements = workers != None and batches == None
    workers = 1 if workers == None else workers
    if type(workers) != "int" or workers < 1:
        fail("spec_test.workers must be a positive integer")
    if batches != None:
        if type(batches) != "int" or batches < 1:
            fail("spec_test.batches must be a positive integer")
        if workers != 1:
            fail("measurement batches and their check each use one CPU; set workers=1")
    if batch_timeout != None and (type(batch_timeout) != "int" or batch_timeout < 1 or batches == None):
        fail("batch_timeout needs batches and a positive number of seconds")
    return struct(
        shard_count = shard_count,
        workers = workers,
        size = size,
        batches = batches,
        batch_timeout = batch_timeout,
        inline_measurements = inline_measurements,
    )

def gradient_test(shard_count = 1, size = None, batches = None, batch_timeout = None):
    """Scheduling for a method declaring @spec(measurements=Gradients(...)).

    Defaults to one batch per gradient case, from the same definition Python
    uses. Across multiple outer conditions each batch can contain more work.
    Batching never changes the cases required by the gradient check.

    Args:
      shard_count: Shards of the final check's outer conditions (default one).
      size: Optional test size for the final check.
      batches: Optional positive batch count overriding the framework default.
      batch_timeout: Optional positive deadline in seconds per measurement action.

    Returns:
      Scheduling options for one entry in ledare_block's test_schedule.
    """
    return spec_test(
        shard_count = shard_count,
        size = size,
        batches = len(GRADIENT_CASES) if batches == None else batches,
        batch_timeout = batch_timeout,
    )

def _spec_tests(name, args, data, deps, size, shard_count, schedule, tags, measurement_args, params, extracted = None, lvs = None):
    default = name + "_conditions" if schedule else name
    parallel_py_test(
        name = default,
        size = size,
        shard_count = shard_count,
        main_module = "ic.ledare.spec.runner",
        args = args + ["--skip-test=" + method for method in sorted(schedule)],
        data = data,
        deps = deps,
        tags = tags,
    )
    tests = [":" + default]
    for method, options in sorted(schedule.items()):
        target = name + "_" + method
        batch_labels = []
        if options.batches != None:
            tool = target + "_measure"
            py_binary(
                name = tool,
                testonly = True,
                main_module = "ic.ledare.spec.runner",
                deps = deps,
                tags = tags + ["manual"],
            )
            for index in range(options.batches):
                batch = target + "_samples_" + str(index)
                measurement_batch(
                    name = batch,
                    testonly = True,
                    runner = ":" + tool,
                    args = measurement_args + ["--test=" + method],
                    params = params,
                    extracted = extracted,
                    lvs = lvs,
                    index = index,
                    count = options.batches,
                    timeout = options.batch_timeout or {"enormous": 3600, "large": 900, "medium": 300, "small": 60}[options.size or size],
                    tags = tags + ["manual"],
                )
                batch_labels.append(":" + batch)
        parallel_py_test(
            name = target,
            workers = options.workers,
            size = options.size or size,
            shard_count = options.shard_count,
            main_module = "ic.ledare.spec.runner",
            args = args + ["--test=" + method] + (["--inline-measurements"] if options.inline_measurements else []) + ["--measurement-input=$(rlocationpath " + batch + ")" for batch in batch_labels],
            data = data + batch_labels,
            deps = deps,
            tags = tags,
        )
        tests.append(":" + target)
    if schedule:
        # Keep the public label checking every method, including the ones
        # with separate CPU budgets, when it is explicitly requested.
        native.test_suite(name = name, tests = tests, tags = tags)

def ledare_block(
        name,
        srcs,
        generator,
        spec,
        params,
        layout = None,
        known_postlayout_failures = {},
        known_asymmetries = {},
        known_mismatches = {},
        deps = [],
        size = "medium",
        shard_count = 8,
        test_schedule = {},
        symmetry_batches = 1,
        symmetry_batch_timeout = 300,
        visibility = None):
    """An IC block: its code, and tests that check it against its spec.

    Creates:

    * `name`: a py_library of the block's code, for other blocks to use. If
      the block is known to fail its spec post-layout on any PDK, it is
      instead a target that fails to build, giving the reason, so that no
      other block can use it; the library is then `name_library`, which only
      the block's own package and scratch code (`//scratch/...`) can use.
    * `name_<pdk>`: for each PDK in `params`, a test that builds the block for
      that PDK and checks it against the spec. It writes a SpecReport textproto
      to the test's undeclared outputs. With a layout generator, the spec's
      tests can measure the layout it draws (`Spec.layout_size`).
    * `name_purity`: a test that the block's code has no side effects.
    * `name_sweep`: a binary that checks variants of the block's parameters
      against its spec, through layout and post-layout simulation if the
      block has a layout. See ic/ledare/docs/sweeps.md.

    With a layout generator, also for each PDK:

    * `name_<pdk>_layout`: the layout, `name_<pdk>.gds`, and its cells as
      data, `name_<pdk>_cells.binpb` (a binary Library, whose cells report
      the dummy transistors they draw); the netlist that LVS compares it
      with, `name_<pdk>.spice`, the schematic's with the cells' dummies
      (see ic/ledare/layout/dummies.py); and its circuit,
      `name_<pdk>_circuit.binpb` (a binary Package).
    * `name_<pdk>_lvs_report`: LVS of the layout against the schematic, a build
      action: its LvsReport, `name_<pdk>_lvs_report.binarypb`, and netgen's
      report, `name_<pdk>_lvs.report`. It succeeds whether or not they match.
    * `name_<pdk>_drc` and `name_<pdk>_lvs`: tests that the layout passes DRC
      and LVS. They write a DrcReport or LvsReport textproto to the test's
      undeclared outputs.
    * `name_<pdk>_extraction`: the netlist extracted from the layout, with
      parasitic capacitances and wire resistance, and with the schematic's
      net names, `name_<pdk>_extracted.spice`. It runs at the same time as
      LVS.
    * `name_<pdk>_symmetry`: a test that the mirror images of nets (by the
      schematic's symmetric and mirrored pairs) have the same parasitics,
      and that the members of the schematic's matched groups meet the
      parasitic rules of their levels, the drops at the operating point
      that the spec names (see ic/ledare/layout/mirror.py), but for the
      rules that `known_mismatches` lists. It writes a SymmetryReport
      textproto to the test's undeclared outputs.
    * `name_<pdk>_matching`: a test that the layout does what the levels of
      the schematic's matched groups ask of it, and of the blocks it places,
      measured from the drawn cell's transistor fingers (see
      ic/ledare/layout/matching.py), but for the rules that
      `known_mismatches` lists. It writes a MatchingReport textproto to the
      test's undeclared outputs. A placed block's shortfall that the cell
      its own matching test draws has by itself is that test's; the test
      knows those cells from the layout and parameters of every block that
      the library depends on (`name_<pdk>_matching_tested`).
    * `name_<pdk>_postlayout`: the spec test, with the extracted netlist as the
      block under test. It fails without simulating if the layout doesn't
      pass LVS.
    * `name_<pdk>_render`: the layout rendered as an image, `name_<pdk>.png`,
      to look at. Tagged "manual": `bazel build` it by name. See "Looking at
      a layout" in ic/ledare/docs/writing_a_block.md.
    * `name_<pdk>_gds`: the layout, for use outside the package. The targets
      above are private to the package, so this is the only way to use the
      layout elsewhere. If the block is known to fail post-layout on the PDK,
      building it fails with the reason.

    and once, for all PDKs:

    * `name_layout_golden`: a test that what the layout generator draws, on
      each PDK, from the parameters and from variants of their
      `ledare.MosfetSize` fields, has the hashes in
      `name_layout_golden.textproto`, and that the transistors' fingers
      recognised in each layout are the schematic's (see
      ic/ledare/layout/fingers.py); `bazel run` it with `-- --update` to
      write the file (which leaves a failure for fingers as it is). See
      "Changing what layout code draws" in ic/ledare/docs/layout.md.

    Args:
      name: Name of the block.
      srcs: The block's own Python files: its spec, and its generator, bench
        and layout generator unless another block's library in `deps`
        provides them. Each file is in one block's `srcs`.
      generator: The schematic generator, as "module:function", where module
        is a file in this package without ".py", e.g. "inverter:inverter".
      spec: The spec class, as "module:Class", e.g. "inverter_spec:InverterSpec".
      layout: The layout generator, as "module:function", or None. Its file
        is in this package, in `srcs` or in another block's library in
        `deps`.
      known_postlayout_failures: Dict from PDK name to why the block is known
        to fail its spec post-layout on that PDK. Its `name_<pdk>_postlayout`
        test is tagged "manual", so that `bazel test //...` skips it until the
        design is fixed; it can still be run by name. Its `name_<pdk>_gds`
        fails to build, so that nothing can use the layout, and so does
        `name`, so that no other block can use the block.
      known_asymmetries: Dict from PDK name to why the block's layout is known
        to give the mirror images of nets different parasitics on that PDK.
        Its `name_<pdk>_symmetry` test is tagged "manual", so that
        `bazel test //...` skips it until the layout is fixed; it can still be
        run by name.
      known_mismatches: Dict from PDK name to the rules of matching that the
        block's layout falls short of on purpose on that PDK, or that the
        block leaves unchecked (the drops, if its spec names no operating
        point): a dict from a matched group, named by its members joined by
        "/" in any order ("M1/M2"; "X1:M1/M2" for a group of the block
        placed as X1), to a dict from each rule to why, which mustn't be
        empty. Its `name_<pdk>_symmetry` test reads the parasitic rules,
        "same drops" and "same coupling", of the block's own groups (see
        RULES in ic/ledare/layout/mirror.py), and its `name_<pdk>_matching`
        test the others (e.g. "dummies"; see RULES in
        ic/ledare/layout/matching.py), which fails on a rule of neither
        test's. Each passes if the rules that it reads that fall short (or,
        for the symmetry test, aren't checked) are exactly these, and fails,
        naming them, if another one does or a listed one doesn't. Unlike
        `known_asymmetries`, this keeps the tests running: a shortfall of
        matching is often a trade-off that lasts, and the block's other
        groups and rules stay checked.
      params: Dict from PDK name (e.g. "sky130A") to the textproto with the
        block's parameters for that PDK.
      deps: Further dependencies, e.g. the block's params proto library and
        other blocks.
      size: Size of the spec tests.
      shard_count: Shards of each spec test (default 8); method/condition cases
        are spread over them, each shard running on one CPU.
      test_schedule: Method name to spec_test(...) options. Each override
        becomes a separate test target, so expensive statistics can reserve
        workers without charging those CPUs to the other conditions. The
        public spec label becomes a test_suite containing every group.
        Declared measurements require an explicit batches or workers choice;
        gradient_test() supplies a default batch count for gradient methods.
      symmetry_batches: Single-CPU measurement actions per symmetry calibration
        (default 1), across all units and bias currents. Sessions stay together.
      symmetry_batch_timeout: Seconds for planning and each calibration action
        (default 300). The final symmetry check uses the medium test timeout.
      visibility: Visibility of the library.
    """
    if type(symmetry_batches) != "int" or symmetry_batches < 1:
        fail("symmetry_batches must be a positive integer")
    if type(symmetry_batch_timeout) != "int" or symmetry_batch_timeout < 1:
        fail("symmetry_batch_timeout must be a positive integer")
    package = native.package_name()
    generator_module, _, generator_function = generator.partition(":")
    spec_module, _, spec_class = spec.partition(":")
    layout_module, _, layout_function = (layout or "").partition(":")
    layout_reference = _module(package, layout_module) + ":" + layout_function

    for method in test_schedule:
        if not method.startswith("test_") or not method.replace("_", "").isalnum():
            fail("test_schedule keys must be test method names, got %r" % method)

    for pdk in known_postlayout_failures:
        if not layout or pdk not in params:
            fail("known_postlayout_failures: %s has no layout on %s" % (name, pdk))
    for pdk in known_asymmetries:
        if not layout or pdk not in params:
            fail("known_asymmetries: %s has no layout on %s" % (name, pdk))
    for pdk, groups in known_mismatches.items():
        if not layout or pdk not in params:
            fail("known_mismatches: %s has no layout on %s" % (name, pdk))
        for group, rules in groups.items():
            for rule, why in rules.items():
                if not why.strip():
                    fail("known_mismatches: %s on %s: %s falls short of %s, but why is empty" % (name, pdk, group, rule))

    # A block that is known to fail post-layout isn't finished, so no other
    # block may build on it: that would hide the failure, which only its
    # BUILD file records.
    library = name
    library_visibility = visibility
    if known_postlayout_failures:
        library = name + "_library"
        library_visibility = ["//scratch:__subpackages__"]
        _unusable(
            name = name,
            reason = "//%s:%s is known to fail its spec post-layout (%s), so no other block can use it until that is fixed; see known_postlayout_failures in its BUILD.bazel. (Scratch code can use :%s.)" % (
                package,
                name,
                "; ".join(["%s: %s" % (pdk, why) for pdk, why in sorted(known_postlayout_failures.items())]),
                library,
            ),
            # Not built by `bazel build //...`, only by what needs it.
            tags = ["manual"],
            visibility = visibility,
        )
    if layout:
        # For the matching tests of the blocks that place this one; see
        # _matching_tested.
        _block_params(
            name = name + "_block_params",
            layout = _module(package, layout.partition(":")[0]) + ":" + layout.partition(":")[2],
            params = params,
            visibility = ["//visibility:private"],
        )
    py_library(
        name = library,
        srcs = srcs,
        data = [":" + name + "_block_params"] if layout else [],
        deps = deps + _FRAMEWORK_DEPS + (["//ic/ledare/layout"] if layout else []),
        visibility = library_visibility,
    )

    # Other packages use the block's code through its library, not its files.
    native.exports_files(srcs, visibility = ["//visibility:private"])

    if layout:
        _layout(
            name,
            library,
            package,
            layout,
            params,
            known_postlayout_failures,
            known_asymmetries,
            known_mismatches,
            generator,
            spec,
            symmetry_batches,
            symmetry_batch_timeout,
        )

    for pdk, params_file in params.items():
        runner_args = [
            "--generator=" + _module(package, generator_module) + ":" + generator_function,
            "--spec=" + _module(package, spec_module) + ":" + spec_class,
            "--params=$(rlocationpath " + params_file + ")",
            "--pdk=" + pdk,
            "--block=//" + package + ":" + name,
        ] + (["--layout=" + layout_reference] if layout else [])
        runner_deps = [
            ":" + library,
            "//ic/ledare/pdk:" + pdk,
            "//ic/ledare/spec:runner",
        ]
        _spec_tests(
            name = name + "_" + pdk,
            args = runner_args,
            data = [params_file],
            deps = runner_deps,
            size = size,
            shard_count = shard_count,
            schedule = test_schedule,
            tags = [],
            measurement_args = [arg for arg in runner_args if not arg.startswith("--params=")],
            params = params_file,
        )
        if layout:
            extracted = name + "_" + pdk + "_extracted.spice"
            lvs_report = name + "_" + pdk + "_lvs_report.binarypb"
            _spec_tests(
                name = name + "_" + pdk + "_postlayout",
                args = runner_args + [
                    "--extracted=$(rlocationpath " + extracted + ")",
                    "--lvs=$(rlocationpath " + lvs_report + ")",
                ],
                data = [params_file, extracted, lvs_report],
                deps = runner_deps,
                size = size,
                shard_count = shard_count,
                schedule = test_schedule,
                tags = ["manual"] if pdk in known_postlayout_failures else [],
                measurement_args = [arg for arg in runner_args if not arg.startswith("--params=")],
                params = params_file,
                extracted = extracted,
                lvs = lvs_report,
            )

    # Checks variants of the parameters; see ic/ledare/docs/sweeps.md.
    py_binary(
        name = name + "_sweep",
        main_module = "ic.ledare.sweep.sweep",
        args = [
            "--block=//" + package + ":" + name,
            "--generator=" + _module(package, generator_module) + ":" + generator_function,
            "--spec=" + _module(package, spec_module) + ":" + spec_class,
        ] + [
            "--params=" + pdk + "=$(rlocationpath " + params_file + ")"
            for pdk, params_file in params.items()
        ] + ([
            "--layout=" + layout_reference,
            "--magic=$(rlocationpath //tools/magic)",
            "--netgen=$(rlocationpath @eda//:netgen)",
            "--klayout=$(rlocationpath //tools/klayout:strmrun)",
        ] if layout else []),
        data = list(params.values()) + ([
            "//tools/magic",
            "@eda//:netgen",
            "//tools/klayout:strmrun",
        ] if layout else []),
        deps = [
            # The library, also if the block is known to fail post-layout:
            # a sweep is how to explore fixes.
            ":" + library,
            "//ic/ledare/sweep",
        ] + ["//ic/ledare/pdk:" + pdk for pdk in params],
    )

    py_test(
        name = name + "_purity",
        size = "small",
        main_module = "ic.ledare.lint.purity",
        args = ["$(rootpaths " + src + ")" for src in srcs],
        data = srcs,
        deps = ["//ic/ledare/lint:purity"],
    )

# The rules of matched groups that the symmetry test checks (see
# ic/ledare/layout/mirror.py); the matching test checks the others.
_PARASITIC_RULES = ["same drops", "same coupling"]

def _quoted(text):
    """`text` as one argument of a test's `args`.

    Bazel replaces `$(...)` and `$$` in them, then splits them as a shell
    would.
    """
    return "'" + text.replace("$", "$$").replace("'", "'\\''") + "'"

def known_mismatches_args(known_mismatches):
    """The matching or symmetry test's `args` for `known_mismatches`.

    Each is `--known=<group>|<rule>|<why>`, quoted so that the test gets it
    whole. ic/ledare/known_failure_test checks that it does.

    Args:
      known_mismatches: Dict from a matched group to a dict from each rule
        to why, as `ledare_block`'s `known_mismatches` has for a PDK.

    Returns:
      A list of arguments, for a test's `args`.
    """
    return [
        "--known=" + _quoted("|".join([group, rule, why]))
        for group, rules in sorted(known_mismatches.items())
        for rule, why in sorted(rules.items())
    ]

def _read_by(test, known_mismatches):
    """The entries of one PDK's `known_mismatches` that `test` reads.

    The symmetry test ("symmetry") reads the parasitic rules, and the
    matching test ("matching") the others.
    """
    return {
        group: {
            rule: why
            for rule, why in rules.items()
            if (rule in _PARASITIC_RULES) == (test == "symmetry")
        }
        for group, rules in known_mismatches.items()
    }

def _layout(
        name,
        library,
        package,
        layout,
        params,
        known_postlayout_failures,
        known_asymmetries,
        known_mismatches,
        generator,
        spec,
        symmetry_batches,
        symmetry_batch_timeout):
    # The layout's targets are private to the package: elsewhere, a layout is
    # only used through name_<pdk>_gds, which exists only if the block passes
    # its spec post-layout.
    private = ["//visibility:private"]
    layout_module, _, layout_function = layout.partition(":")

    # Golden hashes of what the layout generator draws, from the parameters
    # and from variants of their sizes, on every PDK; see "Changing what
    # layout code draws" in ic/ledare/docs/layout.md. The golden file may
    # not exist yet: the test then says how to write it.
    golden_file = name + "_layout_golden.textproto"
    golden = native.glob([golden_file], allow_empty = True)
    py_test(
        name = name + "_layout_golden",
        size = "small",
        main_module = "ic.ledare.layout.block_golden",
        args = [
            "--layout=" + _module(package, layout_module) + ":" + layout_function,
            "--source=" + package + "/" + golden_file,
            "--target=//" + package + ":" + name + "_layout_golden",
        ] + [
            "--params=" + pdk + "=$(rlocationpath " + params_file + ")"
            for pdk, params_file in params.items()
        ] + ["--golden=$(rlocationpath " + file + ")" for file in golden],
        data = list(params.values()) + golden,
        deps = [
            ":" + library,
            "//ic/ledare/layout:block_golden",
        ] + ["//ic/ledare/pdk:" + pdk + "_descriptor" for pdk in params],
        tags = ["layout_golden"],
    )

    generate = name + "_layout_generator"
    py_binary(
        name = generate,
        main_module = "ic.ledare.layout.generate",
        deps = [
            ":" + library,
            "//ic/ledare/layout:generate",
        ] + ["//ic/ledare/pdk:" + pdk + "_descriptor" for pdk in params],
        visibility = private,
    )
    for pdk, params_file in params.items():
        gds = name + "_" + pdk + ".gds"
        cells = name + "_" + pdk + "_cells.binpb"
        spice = name + "_" + pdk + ".spice"
        circuit = name + "_" + pdk + "_circuit.binpb"
        native.genrule(
            name = name + "_" + pdk + "_layout",
            srcs = [params_file],
            outs = [gds, cells, spice, circuit],
            cmd = " ".join([
                "$(execpath :" + generate + ")",
                "--layout=" + _module(package, layout_module) + ":" + layout_function,
                "--params=$(execpath " + params_file + ")",
                "--pdk=" + pdk,
                "--gds=$(execpath " + gds + ")",
                "--cells=$(execpath " + cells + ")",
                "--spice=$(execpath " + spice + ")",
                "--circuit=$(execpath " + circuit + ")",
            ]),
            tools = [":" + generate],
            visibility = private,
        )

        # LVS is a build action rather than a test, so that the post-layout
        # spec test can depend on its report: it runs at the same time as
        # extraction, and the LVS test and the spec test read its report.
        lvs_report = name + "_" + pdk + "_lvs_report.binarypb"
        netgen_report = name + "_" + pdk + "_lvs.report"
        native.genrule(
            name = name + "_" + pdk + "_lvs_report",
            srcs = [gds, spice],
            outs = [lvs_report, netgen_report],
            cmd = " ".join([
                "$(execpath //ic/ledare/layout:lvs)",
                "--gds=$(execpath " + gds + ")",
                "--spice=$(execpath " + spice + ")",
                "--pdk=" + pdk,
                "--magic=$(execpath //tools/magic)",
                "--netgen=$(execpath @eda//:netgen)",
                "--report=$(execpath " + lvs_report + ")",
                "--netgen_report=$(execpath " + netgen_report + ")",
            ]),
            tools = [
                "//ic/ledare/layout:lvs",
                "//tools/magic",
                "@eda//:netgen",
            ],
            visibility = private,
        )
        native.genrule(
            name = name + "_" + pdk + "_extraction",
            srcs = [gds, cells, circuit],
            outs = [name + "_" + pdk + "_extracted.spice"],
            cmd = " ".join([
                "$(execpath //ic/ledare/layout:extract)",
                "--gds=$(execpath " + gds + ")",
                "--cells=$(execpath " + cells + ")",
                "--circuit=$(execpath " + circuit + ")",
                "--pdk=" + pdk,
                "--magic=$(execpath //tools/magic)",
                "--out=$@",
            ]),
            tools = [
                "//ic/ledare/layout:extract",
                "//tools/magic",
            ],
            visibility = private,
        )

        # An image of the layout, for people and agents to look at. Built
        # only on request, also if the block fails its checks.
        native.genrule(
            name = name + "_" + pdk + "_render",
            srcs = [gds],
            outs = [name + "_" + pdk + ".png"],
            cmd = " ".join([
                "$(execpath //ic/ledare/layout:render)",
                "--gds=$<",
                "--pdk=" + pdk,
                "--out=$@",
            ]),
            tools = ["//ic/ledare/layout:render"],
            tags = ["manual"],
            visibility = private,
        )
        if pdk in known_postlayout_failures:
            _unusable(
                name = name + "_" + pdk + "_gds",
                reason = "//%s:%s is known to fail its spec post-layout on %s (%s), so its layout can't be used" % (
                    package,
                    name,
                    pdk,
                    known_postlayout_failures[pdk],
                ),
                # Not built by `bazel build //...`, only by what needs it.
                tags = ["manual"],
            )
        else:
            native.filegroup(name = name + "_" + pdk + "_gds", srcs = [gds])
        tools = {
            "klayout": "//tools/klayout:strmrun",
            "magic": "//tools/magic",
        }

        # DRC runs whichever of Magic and KLayout the PDK's descriptor names.
        py_test(
            name = name + "_" + pdk + "_drc",
            size = "small",
            main_module = "ic.ledare.layout.check",
            args = [
                "drc",
                "--gds=$(rlocationpath " + gds + ")",
                "--pdk=" + pdk,
            ] + [
                "--" + tool + "=$(rlocationpath " + tools[tool] + ")"
                for tool in ("magic", "klayout")
            ],
            data = [gds, tools["magic"], tools["klayout"]],
            deps = [
                "//ic/ledare/layout:check",
                "//ic/ledare/pdk:" + pdk,
            ],
        )
        py_test(
            name = name + "_" + pdk + "_lvs",
            size = "small",
            main_module = "ic.ledare.layout.check",
            args = [
                "lvs",
                "--report=$(rlocationpath " + lvs_report + ")",
                "--netgen_report=$(rlocationpath " + netgen_report + ")",
            ],
            data = [lvs_report, netgen_report],
            deps = ["//ic/ledare/layout:check"],
        )

        # The mirror images of nets must have the same parasitics, and the
        # members of matched groups what their levels ask for; see
        # ic/ledare/layout/mirror.py.
        extracted = name + "_" + pdk + "_extracted.spice"
        generator_module, _, generator_function = generator.partition(":")
        spec_module, _, spec_class = spec.partition(":")
        symmetry_name = name + "_" + pdk + "_symmetry"
        plan_tool = symmetry_name + "_plan_tool"
        batch_tool = symmetry_name + "_batch_tool"
        plan = symmetry_name + "_plan"
        py_binary(
            name = plan_tool,
            testonly = True,
            main_module = "ic.ledare.layout.check",
            deps = [":" + library, "//ic/ledare/layout:check", "//ic/ledare/pdk:" + pdk],
            tags = ["manual"],
            visibility = private,
        )
        py_binary(
            name = batch_tool,
            testonly = True,
            main_module = "ic.ledare.layout.calibration",
            deps = ["//ic/ledare/layout:calibration", "//ic/ledare/pdk:" + pdk],
            tags = ["manual"],
            visibility = private,
        )
        calibration_plan(
            name = plan,
            testonly = True,
            runner = ":" + plan_tool,
            args = [
                "symmetry-plan",
                "--pdk=" + pdk,
                "--generator=" + _module(package, generator_module) + ":" + generator_function,
                "--spec=" + _module(package, spec_module) + ":" + spec_class,
            ],
            params = params_file,
            circuit = circuit,
            extracted = extracted,
            timeout = symmetry_batch_timeout,
            tags = ["manual"],
            visibility = private,
        )
        batch_labels = []
        for index in range(symmetry_batches):
            batch = symmetry_name + "_batch_" + str(index)
            calibration_batch(
                name = batch,
                testonly = True,
                runner = ":" + batch_tool,
                plan = ":" + plan,
                pdk = pdk,
                index = index,
                count = symmetry_batches,
                timeout = symmetry_batch_timeout,
                tags = ["manual"],
                visibility = private,
            )
            batch_labels.append(":" + batch)
        parallel_py_test(
            name = symmetry_name,
            # Simulations are declared dependencies; this one-CPU test
            # combines the complete calibration and checks the parasitics.
            size = "medium",
            main_module = "ic.ledare.layout.check",
            args = [
                "symmetry",
                "--extracted=$(rlocationpath " + extracted + ")",
                "--circuit=$(rlocationpath " + circuit + ")",
                "--pdk=" + pdk,
                "--generator=" + _module(package, generator_module) + ":" + generator_function,
                "--spec=" + _module(package, spec_module) + ":" + spec_class,
                "--params=$(rlocationpath " + params_file + ")",
                "--calibration-plan=$(rlocationpath :" + plan + ")",
            ] + ["--calibration-batch=$(rlocationpath " + batch + ")" for batch in batch_labels] + known_mismatches_args(_read_by("symmetry", known_mismatches.get(pdk, {}))),
            data = [extracted, circuit, params_file, ":" + plan] + batch_labels,
            deps = [
                ":" + library,
                "//ic/ledare/layout:check",
                "//ic/ledare/pdk:" + pdk,
            ],
            tags = ["manual"] if pdk in known_asymmetries else [],
        )

        # How well the matched groups match, measured from the layout drawn
        # in process, as the golden test draws it; see
        # ic/ledare/layout/matching.py. The blocks that the library depends
        # on, each with the parameters that its own test draws it from, say
        # which placed cells' shortfalls are their own tests'.
        tested = name + "_" + pdk + "_matching_tested"
        _matching_tested(
            name = tested,
            deps = [":" + library],
            pdk = pdk,
            visibility = private,
        )
        py_test(
            name = name + "_" + pdk + "_matching",
            size = "small",
            main_module = "ic.ledare.layout.matching",
            args = [
                "--layout=" + _module(package, layout_module) + ":" + layout_function,
                "--params=$(rlocationpath " + params_file + ")",
                "--pdk=" + pdk,
                "@$(rlocationpath :" + tested + ")",
            ] + known_mismatches_args(_read_by("matching", known_mismatches.get(pdk, {}))),
            data = [params_file, ":" + tested],
            deps = [
                ":" + library,
                "//ic/ledare/layout:matching",
                "//ic/ledare/pdk:" + pdk + "_descriptor",
            ],
        )
