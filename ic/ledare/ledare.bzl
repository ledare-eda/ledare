"""Bazel macros for Ledare blocks."""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("@rules_python//python:py_cc_link_params_info.bzl", "PyCcLinkParamsInfo")
load("@rules_python//python:py_info.bzl", "PyInfo")
load("@rules_python//python:py_library.bzl", "py_library")
load("@rules_python//python:py_test.bzl", "py_test")
load("//ic/ledare/layout:layout.bzl", "LedareLayoutInfo", "LedareLvsInfo", "block_layout", "layout_extraction", "layout_gds", "layout_lvs")
load("//ic/ledare/pdk:pdks.bzl", "PDKS")
load("//ic/ledare/spec:simulation.bzl", "SimulationsInfo", "block_arguments", "simulation_pool", "spec_simulations", _simulation_schedule = "simulation_schedule")
load(":block_info.bzl", "LedareBlockInfo")
load(":parallel.bzl", "parallel_py_test")

simulation_schedule = _simulation_schedule

# The symmetry test's simulation stages: as many as its calibration's
# measurement takes (`max_stages` in ic/ledare/layout/calibration.py).
_SYMMETRY_STAGES = 3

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

def _single_file(target):
    """The one file of `target`, such as a built parameter file."""
    files = target.files.to_list()
    if len(files) != 1:
        fail("%s has %d files, not one" % (target.label, len(files)))
    return files[0]

def _files_to_run(target):
    """`target`'s FilesToRunProvider, or None without a target."""
    return target[DefaultInfo].files_to_run if target else None

def _block_impl(ctx):
    if len(ctx.attr.deps) != 1:
        fail("%s forwards one library, not %d" % (ctx.label, len(ctx.attr.deps)))
    code = ctx.attr.deps[0]

    # The block's code, forwarded unchanged, so that what depends on the
    # block imports it as it would the library itself: rules_python reads
    # PyInfo, the default runfiles and, for C extensions,
    # PyCcLinkParamsInfo of a dependency; coverage reads
    # InstrumentedFilesInfo. A rule that reads LedareBlockInfo reads these
    # from the same target. No default files: `$(locations ...)` of a block
    # names none of its sources, which are private to its package.
    providers = [
        DefaultInfo(
            files = depset(),
            default_runfiles = code[DefaultInfo].default_runfiles,
            data_runfiles = code[DefaultInfo].data_runfiles,
        ),
        code[PyInfo],
    ]
    for forwarded in (PyCcLinkParamsInfo, InstrumentedFilesInfo, OutputGroupInfo):
        if forwarded in code:
            providers.append(code[forwarded])

    # Nothing here reaches the runfiles of what depends on the block: a
    # check that needs a file gets it from this provider, as the matching
    # test gets the parameter files of the blocks that it knows as drawn by
    # their own tests (_matching_tested).
    providers.append(LedareBlockInfo(
        block = ctx.attr.block,
        generator = ctx.attr.generator,
        layout = ctx.attr.layout or None,
        layout_generator = _files_to_run(ctx.attr.layout_generator),
        known_mismatches = {pdk: json.decode(groups) for pdk, groups in ctx.attr.known_mismatches.items()},
        parameters_files = {pdk: _single_file(target) for pdk, target in ctx.attr.parameters_files.items()},
        parameters_merger = _files_to_run(ctx.attr.parameters_merger),
        processes = ctx.attr.processes,
        requirements_checker = _files_to_run(ctx.attr.requirements_checker),
        requirements_files = {pdk: _single_file(target) for pdk, target in ctx.attr.requirements_files.items()},
        simulations = simulation_schedule(
            stages = ctx.attr.stages,
            planning_batches = ctx.attr.planning_batches,
            timeout = ctx.attr.timeout,
        ),
        spec = ctx.attr.spec,
        symmetry_simulations = simulation_schedule(
            stages = _SYMMETRY_STAGES,
            planning_batches = 1,
            timeout = ctx.attr.symmetry_timeout,
        ),
    ))
    return providers

# A block's `name` (or `name_library`, for a known post-layout failure): its
# code, which it forwards, and LedareBlockInfo, which `ledare_block` fills
# in. See LedareBlockInfo in block_info.bzl for each value.
_block = rule(
    implementation = _block_impl,
    attrs = {
        "block": attr.string(mandatory = True),
        # The block's code, `name_code`: a list of one, under the name
        # that the aspects which follow a library's dependencies (ty's, and
        # _depended_on) follow.
        "deps": attr.label_list(mandatory = True, providers = [PyInfo]),
        "generator": attr.string(mandatory = True),
        # Dict from process to `known_mismatches` there, as json.encode
        # gives it: an attribute's encoding of nested dicts, not a file
        # format.
        "known_mismatches": attr.string_dict(),
        "layout": attr.string(),
        "layout_generator": attr.label(cfg = "exec", executable = True),
        "parameters_files": attr.string_keyed_label_dict(allow_files = [".textproto"], mandatory = True),
        "parameters_merger": attr.label(cfg = "exec", executable = True, mandatory = True),
        "planning_batches": attr.int(mandatory = True),
        "processes": attr.string_list(mandatory = True),
        "requirements_checker": attr.label(cfg = "exec", executable = True, mandatory = True),
        "requirements_files": attr.string_keyed_label_dict(allow_files = [".textproto"], mandatory = True),
        "spec": attr.string(mandatory = True),
        "stages": attr.int(mandatory = True),
        "symmetry_timeout": attr.int(mandatory = True),
        "timeout": attr.int(mandatory = True),
    },
)

_DependedOnInfo = provider(
    doc = "The blocks that a target depends on, by their LedareBlockInfo.",
    fields = {"blocks": "Depset of (layout, PDK, parameter File) tuples."},
)

def _depended_on_impl(target, ctx):
    # What a block's own tests draw its layout from: for the matching tests
    # of the blocks that place it, which leave to its own test what the cell
    # that that test draws falls short of by itself (see
    # ic/ledare/layout/matching.py).
    direct = []
    if LedareBlockInfo in target and target[LedareBlockInfo].layout:
        info = target[LedareBlockInfo]
        direct = [(info.layout, pdk, file) for pdk, file in info.parameters_files.items()]
    transitive = []
    for attribute in ("deps", "data"):
        value = getattr(ctx.rule.attr, attribute, [])
        if type(value) == "list":
            transitive += [dep[_DependedOnInfo].blocks for dep in value if _DependedOnInfo in dep]

    # A block's own after those of the blocks that its code depends on.
    return [_DependedOnInfo(blocks = depset(transitive = transitive + [depset(direct)]))]

# Gathers the LedareBlockInfo of every block in a library's dependencies.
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

def _arguments_file(ctx, args):
    """Writes `args` to `<label>.args`, one a line; returns the File.

    A runner reads such a file as `@<its path in the runfiles>`. A line
    can't carry an argument that is empty or has a line break, and the
    runner would read one that starts with `@` as the path of another file
    of arguments, from its working directory, so each fails the build.
    """
    for arg in args:
        problem = None
        if not arg:
            problem = "is empty"
        elif "\n" in arg:
            problem = "is more than a line"
        elif arg.startswith("@"):
            problem = "the runner would read as the path of another file of arguments"
        if problem:
            fail("%s: a file of arguments, one a line, can't carry the argument %r, which %s" % (ctx.label, arg, problem))
    out = ctx.actions.declare_file(ctx.label.name + ".args")
    ctx.actions.write(out, "".join([arg + "\n" for arg in args]))
    return out

def _spec_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    simulations = ctx.attr.simulations[SimulationsInfo]
    files = [info.parameters_files[pdk], info.requirements_files[pdk]]
    args = block_arguments(info, pdk) + [
        "--parameters-file=" + _rlocationpath(ctx, files[0]),
        "--requirements-file=" + _rlocationpath(ctx, files[1]),
    ]
    for flag, file in (("--extracted", ctx.file.extracted), ("--lvs", ctx.file.lvs)):
        if file:
            args.append(flag + "=" + _rlocationpath(ctx, file))
            files.append(file)
    args.append("--simulation-manifest=" + _rlocationpath(ctx, simulations.manifest))
    args += ["--simulation-results=" + _rlocationpath(ctx, result) for result in simulations.results]
    out = _arguments_file(ctx, args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files + [simulations.manifest] + simulations.results),
    )]

# A spec check's arguments, a file of them, one a line, which the test reads
# (`@` and its path in the runfiles; see ic/ledare/spec/runner.py): what
# names the block, its parameters and requirements on the process, from its
# LedareBlockInfo, and its simulations, from the pool, which says at
# analysis time how many stages they have. With those files in its
# runfiles.
_spec_arguments = rule(
    implementation = _spec_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "extracted": attr.label(allow_single_file = True),
        "lvs": attr.label(allow_single_file = True),
        "pdk": attr.string(mandatory = True),
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
    },
)

def _spec_check(name, block, pdk, size, shard_count, tags, extracted = None, lvs = None):
    """A test of `block` against its spec on `pdk`, and what it reads.

    Its arguments and its simulations come from the block's LedareBlockInfo
    at analysis time; what is chosen when BUILD files load, the test's size,
    shards and tags, is given here.

    Args:
      name: The test, `<name>_<pdk>` or `<name>_<pdk>_postlayout`.
      block: The block's `name` (`name_library` for a known post-layout
        failure), which returns its LedareBlockInfo.
      pdk: The process, one of the block's.
      size: The test's size.
      shard_count: The test's shards.
      tags: The test's tags; its other targets are also "manual".
      extracted: The extracted netlist, for a check after layout.
      lvs: The LVS report of the layout, with `extracted`.
    """
    deps = [block, "//ic/ledare/pdk:" + pdk, "//ic/ledare/spec:runner"]

    # The planner, which the pool runs: the test's own program, as a
    # binary, so it imports what the test does and nothing else. It
    # depends on the block's `name`, its target, not its sources: it isn't
    # in LedareBlockInfo (see block_info.bzl).
    planner = name + "_simulations_plan"
    py_binary(
        name = planner,
        testonly = True,
        main_module = "ic.ledare.spec.runner",
        deps = deps,
        tags = tags + ["manual"],
    )
    pool = name + "_simulations"
    spec_simulations(
        name = pool,
        testonly = True,
        block = block,
        pdk = pdk,
        runner = ":" + planner,
        extracted = extracted,
        lvs = lvs,
        models = "//ic/ledare/pdk:" + pdk + "_simulation",
        model_root = "//ic/ledare/pdk:" + pdk + "_root",
        tags = tags + ["manual"],
    )
    arguments = name + "_arguments"
    _spec_arguments(
        name = arguments,
        testonly = True,
        block = block,
        pdk = pdk,
        simulations = ":" + pool,
        extracted = extracted,
        lvs = lvs,
        tags = tags + ["manual"],
    )
    parallel_py_test(
        name = name,
        size = size,
        shard_count = shard_count,
        main_module = "ic.ledare.spec.runner",
        args = ["@$(rlocationpath :" + arguments + ")"],
        data = [":" + arguments],
        deps = deps,
        tags = tags,
    )

def ledare_block(
        name,
        srcs,
        generator,
        spec,
        parameters_files = {},
        requirements_files = {},
        parameters = {},
        requirements = {},
        layout = None,
        known_postlayout_failures = {},
        known_asymmetries = {},
        known_mismatches = {},
        deps = [],
        size = "small",
        shard_count = 1,
        simulations = None,
        symmetry_batch_timeout = 300,
        visibility = None,
        layout_golden = None):
    """An IC block: its code, and tests that check it against its spec.

    Creates:

    * `name`: the block, for other blocks to use: a rule that forwards the
      block's code (`name_code`), so that what depends on it imports the
      code as from a py_library, and returns LedareBlockInfo (see
      block_info.bzl), what the block's checks are built from. If the block
      is known to fail its spec post-layout on any PDK, it is instead a
      target that fails to build, giving the reason, so that no other block
      can use it; the block is then `name_library`, which only the block's
      own package and scratch code (`//scratch/...`) can use.
    * `name_code`: the py_library of the block's code, private to the
      package, which `name` forwards, and which the binaries that its
      LedareBlockInfo names import (the layout generator, and the tools
      that build the block's parameters and requirements): `name` depends
      on them, so they can't depend on it.
    * `name_<pdk>`: for each of the block's PDKs, the keys of
      `parameters_files` and `parameters`, a test that builds the block for
      that PDK and checks it against the spec, with its requirements for
      that PDK (`name_<pdk>_requirements`). It writes a
      SpecReport textproto to the test's undeclared outputs. With a layout
      generator, the spec's tests can measure the layout it draws
      (`Spec.layout_size`). Rules build its simulations
      (`name_<pdk>_simulations`) and its arguments
      (`name_<pdk>_arguments`) from the LedareBlockInfo of `name`, or of
      `name_library` for a block known to fail post-layout.
    * `name_<pdk>_requirements`: for each PDK, the requirements that every
      target of the block reads, `name_<pdk>_requirements.textproto`, built
      from the PDK's file of `requirements_files` with its values of
      `requirements` merged over it, after checking them against the
      requirements message that the spec declares, or, for a block without
      either, from none, which only a spec of `NoRequirements` accepts (see
      ic/ledare/requirements.py). A test or binary that reads the block's
      requirements gets this file from BUILD (`built_requirements`).
    * `name_<pdk>_parameters`: for each PDK, the block's parameters, as
      its targets use them: the file of `parameters_files` with its values
      of `parameters` merged over it, `name_<pdk>_parameters.textproto`
      (see ic/ledare/merged_parameters.py), or else an alias of the file. A
      test or binary that reads the block's parameters gets this file from
      BUILD (`built_parameters`).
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
      `name_<pdk>_circuit.binpb` (a binary Package). A rule draws it with
      the layout generator from the parameters on the PDK, which it reads
      from `name`'s LedareBlockInfo, and returns them as LedareLayoutInfo
      (ic/ledare/layout/layout.bzl), from which the rules below read them.
    * `name_<pdk>_lvs_report`: LVS of the layout against the schematic, a build
      action: its LvsReport, `name_<pdk>_lvs_report.binarypb`, and netgen's
      report, `name_<pdk>_lvs.report`. It succeeds whether or not they match.
    * `name_<pdk>_drc` and `name_<pdk>_lvs`: tests that the layout passes DRC
      and LVS. They write a DrcReport or LvsReport textproto to the test's
      undeclared outputs. Rules write their arguments
      (`name_<pdk>_drc_arguments`, `name_<pdk>_lvs_arguments`) from the
      layout's LedareLayoutInfo and LVS's LedareLvsInfo.
    * `name_<pdk>_extraction`: the netlist extracted from the layout, with
      parasitic capacitances and wire resistance, and with the schematic's
      net names, `name_<pdk>_extracted.spice`. It runs at the same time as
      LVS.
    * `name_<pdk>_symmetry`: a test of explicit electrical intents: equality
      of mirror-related parasitics where ParasiticSymmetry requests it,
      and the wiring drops/coupling requested for matched groups,
      the drops at the operating point
      that the spec names (see ic/ledare/layout/mirror.py), but for the
      rules that `known_mismatches` lists. It writes a SymmetryReport
      textproto to the test's undeclared outputs.
    * `name_<pdk>_matching`: a test that the layout does what the geometric intents of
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
      pass LVS. Its simulations (`name_<pdk>_postlayout_simulations`) and
      arguments (`name_<pdk>_postlayout_arguments`) are built as
      `name_<pdk>`'s are.
    * `name_<pdk>_render`: the layout rendered as an image, `name_<pdk>.png`,
      to look at. Tagged "manual": `bazel build` it by name. See "Looking at
      a layout" in ic/ledare/docs/writing_a_block.md.
    * `name_<pdk>_gds`: the layout, for use outside the package. The targets
      above are private to the package, so this is the only way to use the
      layout elsewhere. If the block is known to fail post-layout on the PDK,
      building it fails with the reason.

    and once, for all PDKs:

    * `name_layout_golden`: a test that what the layout generator draws from
      the parameters on each PDK has the hashes in
      `name_layout_golden.textproto` (or `layout_golden`), and that the
      transistors' fingers recognised in each layout are the schematic's (see
      ic/ledare/layout/fingers.py); `bazel run` it with `-- --update` to
      write the file (which leaves a failure for fingers as it is). See
      `layout_golden_test`, and "Changing what layout code draws" in
      ic/ledare/docs/layout.md.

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
        to fail its spec post-layout on that PDK, which mustn't be blank. Its `name_<pdk>_postlayout`
        test is tagged "manual", so that `bazel test //...` skips it until the
        design is fixed; it can still be run by name. Its `name_<pdk>_gds`
        fails to build, so that nothing can use the layout, and so does
        `name`, so that no other block can use the block.
      known_asymmetries: Dict from PDK name to why the block's layout is known
        to give the mirror images of nets different parasitics on that PDK,
        which mustn't be blank.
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
      parameters_files: Dict from PDK name (e.g. "sky130A") to the textproto
        with the block's parameters for that PDK. The block's PDKs are the
        keys of this and of `parameters`, each one of `PDKS` in
        ic/ledare/pdk/pdks.bzl, as are the keys of `requirements_files` and
        `requirements`; another fails when the BUILD file loads.
      requirements_files: Dict from PDK name to the textproto with what the
        block's use requires on that PDK, the conditions and limits that its
        spec reads as `self.requirements`: a message of the type that the
        spec declares (`Spec[InverterParameters, InverterRequirements]`).
        Its keys and those of `requirements` are the block's PDKs. A field
        that the message doesn't have, a required one that the file and
        `requirements` leave out, or a unit without its value, fails the
        build, naming the block and the PDK. Both are empty (the default)
        for a block whose spec declares `NoRequirements`, whose limits are
        still constants of its spec.
      parameters: Dict from PDK name to a dict of parameters that the block
        states inline on that PDK, such as `{"gf180mcuD": {"w": {"um":
        3.6}}, "sky130A": {...}}`, a dict per PDK. Each is merged over the
        PDK's file of `parameters_files`, or is the block's parameters there
        if it has none. The parameters message's descriptor maps it
        (`parameters.with_values`): a key names a field, a dict sets a
        message (`{"um": 3.6}` a `Length`), a list a repeated field, and a
        string an enum by its value's name. A key replaces the file's value,
        a list too, and a dict is merged field by field.
        `name_<pdk>_parameters` gets the dict as `json.encode` on its
        command line, an action's argument, not a file format, and fails,
        naming the block, the PDK and the field's path, on a misspelled or
        ill-typed field.
      requirements: Dict from PDK name to a dict of requirements that the
        block states inline on that PDK, merged over its file of
        `requirements_files` as `parameters` is, and checked as the file is.
      deps: Further dependencies, e.g. the proto library of the block's
        parameters, and other blocks.
      size: Size of the prepared-data spec checks (default small).
      shard_count: Shards of each spec check (default 1); method/condition cases
        are spread over them, each shard running on one CPU.
      simulations: simulation_schedule(...) options for the shared pool:
        maximum stage depth, planning batches and per-action timeout. Solver
        sessions are deduplicated before check sharding; every solve uses one CPU.
      symmetry_batch_timeout: Seconds for planning and each calibration action
        (default 300). The final symmetry check uses the medium test timeout.
      visibility: Visibility of `name`, the block.
      layout_golden: Golden file's path within the package (default
        name_layout_golden.textproto); may include a subdirectory.
    """
    if type(symmetry_batch_timeout) != "int" or symmetry_batch_timeout < 1:
        fail("symmetry_batch_timeout must be a positive integer")
    for attribute, inline in (("parameters", parameters), ("requirements", requirements)):
        if type(inline) != "dict":
            fail("%s: %s's %s is a %s, not a dict from PDK name to a dict of values" % (attribute, name, attribute, type(inline)))
        for pdk, values in inline.items():
            if type(values) != "dict":
                fail("%s: %s's %s on %s is a %s, not a dict of values" % (attribute, name, attribute, pdk, type(values)))

    # A misspelled PDK would be a process of its own, and the one meant
    # would keep its file's values.
    for attribute, by_pdk in (
        ("parameters_files", parameters_files),
        ("requirements_files", requirements_files),
        ("parameters", parameters),
        ("requirements", requirements),
    ):
        for pdk in by_pdk:
            if pdk not in PDKS:
                fail("%s: %s names %s, which isn't a PDK of Ledare's (%s; ic/ledare/pdk/pdks.bzl)" % (attribute, name, pdk, ", ".join(PDKS)))

    # The block's PDKs, which its parameters and requirements name, in the
    # order of `parameters_files`.
    processes = list(parameters_files) + [pdk for pdk in parameters if pdk not in parameters_files]
    if not processes:
        fail("%s has no parameters on any PDK: parameters_files and parameters are empty" % name)
    package = native.package_name()
    generator_module, _, generator_function = generator.partition(":")
    spec_module, _, spec_class = spec.partition(":")
    layout_module, _, layout_function = (layout or "").partition(":")
    layout_reference = _module(package, layout_module) + ":" + layout_function

    # A reason is what a known failure claims, and what `name_<pdk>_gds`
    # and `name` fail to build with.
    for attribute, known in (
        ("known_postlayout_failures", known_postlayout_failures),
        ("known_asymmetries", known_asymmetries),
    ):
        for pdk, why in known.items():
            if not layout or pdk not in processes:
                fail("%s: %s has no layout on %s" % (attribute, name, pdk))
            if not why.strip():
                fail("%s: %s on %s: why is empty" % (attribute, name, pdk))
    for pdk, groups in known_mismatches.items():
        if not layout or pdk not in processes:
            fail("known_mismatches: %s has no layout on %s" % (name, pdk))
        for group, rules in groups.items():
            for rule, why in rules.items():
                if not why.strip():
                    fail("known_mismatches: %s on %s: %s falls short of %s, but why is empty" % (name, pdk, group, rule))

    required = sorted({pdk: None for pdk in list(requirements_files) + list(requirements)})
    if required and required != sorted(processes):
        fail("requirements_files and requirements: %s has parameters on %s, but requirements on %s" % (
            name,
            ", ".join(sorted(processes)),
            ", ".join(required),
        ))

    # Each PDK's parameters, which every target of the block uses and tests
    # and binaries read (see `built_parameters`).
    parameters_files = _merged_parameters(name, package, generator, processes, parameters_files, parameters)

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

    # The block's code, which `name` forwards, and which the binaries that
    # `name` names import: `name` depends on them, so they can't depend on
    # it.
    code = ":" + name + "_code"
    py_library(
        name = name + "_code",
        srcs = srcs,
        deps = deps + _FRAMEWORK_DEPS + (["//ic/ledare/layout"] if layout else []),
        visibility = ["//visibility:private"],
    )

    # Other packages use the block's code through `name`, not its files.
    native.exports_files(srcs, visibility = ["//visibility:private"])

    requirement_targets = _requirements(name, package, spec, processes, requirements_files, requirements)
    schedule = simulations or simulation_schedule()

    # The block: its code, and what its checks are built from.
    _block(
        name = library,
        deps = [code],
        block = "//%s:%s" % (package, name),
        generator = _module(package, generator_module) + ":" + generator_function,
        spec = _module(package, spec_module) + ":" + spec_class,
        layout = layout_reference if layout else "",
        processes = processes,
        parameters_files = parameters_files,
        requirements_files = requirement_targets,
        known_mismatches = {pdk: json.encode(groups) for pdk, groups in known_mismatches.items()},
        stages = schedule.stages,
        planning_batches = schedule.planning_batches,
        timeout = schedule.timeout,
        symmetry_timeout = symmetry_batch_timeout,
        layout_generator = ":" + name + "_layout_generator" if layout else None,
        requirements_checker = ":" + name + "_requirements_check",
        parameters_merger = ":" + name + "_merged_parameters",
        visibility = library_visibility,
    )

    if layout:
        _layout(
            name,
            library,
            code,
            package,
            layout,
            parameters_files,
            requirement_targets,
            known_postlayout_failures,
            known_asymmetries,
            known_mismatches,
            generator,
            spec,
            symmetry_batch_timeout,
            layout_golden,
        )

    for pdk in processes:
        _spec_check(
            name = name + "_" + pdk,
            block = ":" + library,
            pdk = pdk,
            size = size,
            shard_count = shard_count,
            tags = [],
        )
        if layout:
            _spec_check(
                name = name + "_" + pdk + "_postlayout",
                block = ":" + library,
                pdk = pdk,
                size = size,
                shard_count = shard_count,
                tags = ["manual"] if pdk in known_postlayout_failures else [],
                extracted = name + "_" + pdk + "_extracted.spice",
                lvs = name + "_" + pdk + "_lvs_report.binarypb",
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
            "--parameters-file=" + pdk + "=$(rlocationpath " + parameters_file + ")"
            for pdk, parameters_file in parameters_files.items()
        ] + [
            "--requirements-file=" + pdk + "=$(rlocationpath " + requirements_file + ")"
            for pdk, requirements_file in requirement_targets.items()
        ] + ([
            "--layout=" + layout_reference,
            "--magic=$(rlocationpath //tools/magic)",
            "--netgen=$(rlocationpath @eda//:netgen)",
            "--klayout=$(rlocationpath //tools/klayout:strmrun)",
        ] if layout else []),
        data = list(parameters_files.values()) + list(requirement_targets.values()) + ([
            "//tools/magic",
            "@eda//:netgen",
            "//tools/klayout:strmrun",
        ] if layout else []),
        deps = [
            # The library, also if the block is known to fail post-layout:
            # a sweep is how to explore fixes.
            ":" + library,
            "//ic/ledare/sweep",
        ] + ["//ic/ledare/pdk:" + pdk for pdk in parameters_files],
    )

    py_test(
        name = name + "_purity",
        size = "small",
        main_module = "ic.ledare.lint.purity",
        args = ["$(rootpaths " + src + ")" for src in srcs],
        data = srcs,
        deps = ["//ic/ledare/lint:purity"],
    )

def _requirements(name, package, spec, processes, requirements_files, requirements):
    """The requirement files that the block's targets read, by PDK.

    Each PDK's file of `requirements_files`, with its values of
    `requirements` merged over it, is checked against the requirements
    message that the spec declares, and built anew as
    `name_<pdk>_requirements.textproto` (see `requirements_files` in
    `ledare_block`). A block without either has them built from none,
    which checks that its spec needs none (`NoRequirements`): a spec that
    declares a message with required fields fails there, naming them.
    """

    # The tool imports the spec from the block's code (see `name_code`).
    tool = name + "_requirements_check"
    py_binary(
        name = tool,
        main_module = "ic.ledare.requirements",
        deps = [":" + name + "_code", "//ic/ledare:requirements"],
        visibility = ["//visibility:private"],
    )
    spec_module, _, spec_class = spec.partition(":")
    built = {}
    for pdk in processes:
        file = requirements_files.get(pdk)
        target = name + "_" + pdk + "_requirements"
        native.genrule(
            name = target,
            srcs = [file] if file else [],
            outs = [target + ".textproto"],
            cmd = " ".join([
                "$(execpath :" + tool + ")",
                "--spec=" + _module(package, spec_module) + ":" + spec_class,
                "--source=" + _quoted("//%s:%s on %s" % (package, name, pdk)),
                "--out=$@",
            ] + (["--file=$(execpath " + file + ")"] if file else []) + (
                ["--values=" + _quoted(json.encode(requirements[pdk]))] if pdk in requirements else []
            )),
            tools = [":" + tool],
        )
        built[pdk] = ":" + target
    return built

def _merged_parameters(name, package, generator, processes, parameters_files, parameters):
    """The parameter files that the block's targets use, by PDK.

    Each is `name_<pdk>_parameters`: where the block states `parameters` on
    the PDK, a file built from them, merged over its file of
    `parameters_files` if it has one, `name_<pdk>_parameters.textproto`
    (see `parameters` in `ledare_block`); elsewhere, an alias of its file.
    """

    # The tool imports the generator from the block's code (see
    # `name_code`). Every block has it, also one that states no
    # `parameters`, as its LedareBlockInfo names it for what merges values
    # over the block's.
    tool = name + "_merged_parameters"
    py_binary(
        name = tool,
        main_module = "ic.ledare.merged_parameters",
        deps = [":" + name + "_code", "//ic/ledare:merged_parameters"],
        visibility = ["//visibility:private"],
    )
    generator_module, _, generator_function = generator.partition(":")
    built = {}
    for pdk in processes:
        target = name + "_" + pdk + "_parameters"
        if native.existing_rule(target):
            fail("%s: the package already has a rule %s, which is the name of the block's parameters on %s" % (name, target, pdk))
        file = parameters_files.get(pdk)
        if pdk not in parameters:
            native.alias(name = target, actual = file)
            built[pdk] = file
            continue
        out = target + ".textproto"
        native.genrule(
            name = target,
            srcs = [file] if file else [],
            outs = [out],
            cmd = " ".join([
                "$(execpath :" + tool + ")",
                "--generator=" + _module(package, generator_module) + ":" + generator_function,
                "--values=" + _quoted(json.encode(parameters[pdk])),
                "--source=" + _quoted("//%s:%s on %s" % (package, name, pdk)),
                "--out=$@",
            ] + (["--file=$(execpath " + file + ")"] if file else [])),
            tools = [":" + tool],
        )
        built[pdk] = ":" + out
    return built

# The rules of matched groups that the symmetry test checks (see
# ic/ledare/layout/mirror.py); the matching test checks the others.
_PARASITIC_RULES = ["same drops", "same coupling"]

def _quoted(text):
    """`text` as one argument of a test's `args`.

    Bazel replaces `$(...)` and `$$` in them, then splits them as a shell
    would.
    """
    return "'" + text.replace("$", "$$").replace("'", "'\\''") + "'"

def _built(block, processes, named, kind):
    """The `args`, `data` and `files` of `block`'s built files of a kind.

    `kind` is "parameters" or "requirements"; see `built_parameters`.
    """
    package, colon, name = block.partition(":")
    if not colon:
        name = package.rpartition("/")[2]
    files = {
        pdk: package + ":" + name + "_" + pdk + "_" + kind
        for pdk in processes
    }
    return struct(
        args = [
            "--" + kind + "-file=" + (name + ":" if named else "") + pdk + "=$(rlocationpath " + target + ")"
            for pdk, target in files.items()
        ],
        data = list(files.values()),
        files = files,
    )

def built_parameters(block, processes, named = False):
    """How BUILD passes a test or binary a block's built parameters.

    `ledare_block` makes `name_<pdk>_parameters`, the block's parameters on
    each PDK as its targets use them. A test or binary that reads them gets
    each as an argument, `--parameters-file=<pdk>=$(rlocationpath ...)`,
    with the target in its `data`, which ic/ledare/built.py reads; it never
    builds a path to the block's files.

    Args:
      block: the block, e.g. ":ota", "//ic/blocks/ota" or
        "//ic/blocks/ota:ota_fast": the name before `_<pdk>_parameters`.
      processes: the PDK names, a list or a dict keyed by them, such as the
        block's `parameters_files`.
      named: whether to key each file `<name>:<pdk>`, for a test that reads
        several blocks' parameters, rather than by the PDK.

    Returns:
      A struct of `args` and `data`, for a test's or a binary's attributes
      (add several blocks' together), and `files`, a dict from PDK name to
      the target, for the `parameters_files` of `layout_golden_test`,
      `picture_explain` and `picture_explain_test`.
    """
    return _built(block, processes, named, "parameters")

def built_requirements(block, processes, named = False):
    """How BUILD passes a test or binary a block's built requirements.

    As `built_parameters`, for `name_<pdk>_requirements`, which
    `ledare_block` makes on every PDK: each as
    `--requirements-file=<pdk>=$(rlocationpath ...)`, which
    ic/ledare/built.py reads (`requirement_files`).

    Args:
      block: the block, as for `built_parameters`.
      processes: the PDK names, as for `built_parameters`.
      named: whether to key each file `<name>:<pdk>`.

    Returns:
      A struct of `args`, `data` and `files`, as `built_parameters`'s.
    """
    return _built(block, processes, named, "requirements")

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

def _drc_arguments_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    magic = ctx.attr._magic[DefaultInfo]
    klayout = ctx.attr._klayout[DefaultInfo]
    tools = [magic.files_to_run.executable, klayout.files_to_run.executable]
    out = _arguments_file(ctx, [
        "drc",
        "--gds=" + _rlocationpath(ctx, layout.gds),
        "--pdk=" + layout.pdk,
        "--magic=" + _rlocationpath(ctx, tools[0]),
        "--klayout=" + _rlocationpath(ctx, tools[1]),
    ])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, layout.gds] + tools).merge_all([
            magic.default_runfiles,
            klayout.default_runfiles,
        ]),
    )]

# The DRC test's arguments, a file of them, one a line, which the test reads
# (`@` and its path in the runfiles; see ic/ledare/layout/check.py): the
# layout's GDS and process, from its LedareLayoutInfo, and the tools that run
# the decks that the PDK's descriptor names. With them in its runfiles.
_drc_arguments = rule(
    implementation = _drc_arguments_impl,
    attrs = {
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "_klayout": attr.label(default = "//tools/klayout:strmrun", executable = True, cfg = "target"),
        "_magic": attr.label(default = "//tools/magic", executable = True, cfg = "target"),
    },
)

def _lvs_arguments_impl(ctx):
    lvs = ctx.attr.lvs[LedareLvsInfo]
    out = _arguments_file(ctx, [
        "lvs",
        "--report=" + _rlocationpath(ctx, lvs.report),
        "--netgen_report=" + _rlocationpath(ctx, lvs.netgen_report),
    ])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, lvs.report, lvs.netgen_report]),
    )]

# The LVS test's arguments, a file of them, as `_drc_arguments`: LVS's
# reports, from its LedareLvsInfo, with them in its runfiles.
_lvs_arguments = rule(
    implementation = _lvs_arguments_impl,
    attrs = {
        # The layout's `name_<pdk>_lvs_report`.
        "lvs": attr.label(mandatory = True, providers = [LedareLvsInfo]),
    },
)

def _layout_targets(name, block, pdk, known_failure = None):
    """A block's layout on `pdk`, what checks it, and its GDS for others.

    The layout's rule reads the layout generator, its binary and the
    parameters on `pdk` from the block's LedareBlockInfo, and the rules that
    check the layout read its files from its LedareLayoutInfo
    (ic/ledare/layout/layout.bzl). What is chosen when BUILD files load is
    stated here: the targets' names and their outputs', which other targets
    name as files, the tests' sizes and dependencies (the DRC test's PDK,
    whose decks it runs), and whether the block is known to fail
    post-layout. Whether the block has a layout is known then too: call
    this only for one that has. See `ledare_block` for each target.

    Args:
      name: The targets' prefix, `<block>_<pdk>`.
      block: The block's `name` (`name_library` for a known post-layout
        failure), which returns its LedareBlockInfo.
      pdk: The process, one of the block's.
      known_failure: Why the block is known to fail its spec post-layout on
        `pdk`, which `name_gds` then fails to build with, or None.
    """

    if known_failure != None and not known_failure.strip():
        fail("%s: the reason why the block is known to fail post-layout on %s is empty" % (name, pdk))

    # The layout's targets are private to the package: elsewhere, a layout is
    # only used through name_<pdk>_gds, which fails to build, giving the
    # reason, if the block is known to fail its spec post-layout there.
    private = ["//visibility:private"]
    layout = ":" + name + "_layout"
    gds = name + ".gds"
    block_layout(
        name = name + "_layout",
        block = block,
        pdk = pdk,
        gds = gds,
        cells = name + "_cells.binpb",
        spice = name + ".spice",
        circuit = name + "_circuit.binpb",
        visibility = private,
    )

    # LVS runs at the same time as extraction, and the LVS test and the spec
    # test after layout read its report.
    layout_lvs(
        name = name + "_lvs_report",
        layout = layout,
        report = name + "_lvs_report.binarypb",
        netgen_report = name + "_lvs.report",
        visibility = private,
    )
    layout_extraction(
        name = name + "_extraction",
        layout = layout,
        extracted = name + "_extracted.spice",
        visibility = private,
    )

    # An image of the layout, for people and agents to look at. Built
    # only on request, also if the block fails its checks.
    native.genrule(
        name = name + "_render",
        srcs = [gds],
        outs = [name + ".png"],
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
    layout_gds(
        name = name + "_gds",
        layout = layout,
        known_failure = known_failure or "",
        # Not built by `bazel build //...`, only by what needs it.
        tags = ["manual"] if known_failure != None else [],
    )

    # DRC runs whichever of Magic and KLayout the PDK's descriptor names,
    # with the PDK's decks.
    _drc_arguments(
        name = name + "_drc_arguments",
        testonly = True,
        layout = layout,
        tags = ["manual"],
        visibility = private,
    )
    py_test(
        name = name + "_drc",
        size = "small",
        main_module = "ic.ledare.layout.check",
        args = ["@$(rlocationpath :" + name + "_drc_arguments)"],
        data = [":" + name + "_drc_arguments"],
        deps = [
            "//ic/ledare/layout:check",
            "//ic/ledare/pdk:" + pdk,
        ],
    )
    _lvs_arguments(
        name = name + "_lvs_arguments",
        testonly = True,
        lvs = ":" + name + "_lvs_report",
        tags = ["manual"],
        visibility = private,
    )
    py_test(
        name = name + "_lvs",
        size = "small",
        main_module = "ic.ledare.layout.check",
        args = ["@$(rlocationpath :" + name + "_lvs_arguments)"],
        data = [":" + name + "_lvs_arguments"],
        deps = ["//ic/ledare/layout:check"],
    )

def _layout(
        name,
        library,
        code,
        package,
        layout,
        parameters_files,
        requirements,
        known_postlayout_failures,
        known_asymmetries,
        known_mismatches,
        generator,
        spec,
        symmetry_batch_timeout,
        layout_golden):
    # Private to the package, as the layout's targets are (`_layout_targets`).
    private = ["//visibility:private"]
    layout_module, _, layout_function = layout.partition(":")

    # Golden hashes of what the layout generator draws from the parameters
    # on every PDK; see "Changing what layout code draws" in
    # ic/ledare/docs/layout.md.
    layout_golden_test(
        name = name + "_layout_golden",
        block = ":" + library,
        layout = layout,
        parameters_files = parameters_files,
        golden = layout_golden or name + "_layout_golden.textproto",
    )

    # It imports the block's code from `code`, as LedareBlockInfo names it
    # (see `name_code`), whence the layout's rule runs it.
    generate = name + "_layout_generator"
    py_binary(
        name = generate,
        main_module = "ic.ledare.layout.generate",
        deps = [
            code,
            "//ic/ledare/layout:generate",
        ] + ["//ic/ledare/pdk:" + pdk + "_descriptor" for pdk in parameters_files],
        visibility = private,
    )
    for pdk, parameters_file in parameters_files.items():
        _layout_targets(
            name = name + "_" + pdk,
            block = ":" + library,
            pdk = pdk,
            known_failure = known_postlayout_failures.get(pdk),
        )

        # The mirror images of nets must have the same parasitics, and the
        # members of matched groups what their levels ask for; see
        # ic/ledare/layout/mirror.py.
        circuit = name + "_" + pdk + "_circuit.binpb"
        extracted = name + "_" + pdk + "_extracted.spice"
        generator_module, _, generator_function = generator.partition(":")
        spec_module, _, spec_class = spec.partition(":")
        symmetry_name = name + "_" + pdk + "_symmetry"
        plan_tool = symmetry_name + "_plan_tool"
        pool = symmetry_name + "_simulations"

        # As the spec's planner, it depends on the block's `name`, and the
        # pool takes it as its runner.
        py_binary(
            name = plan_tool,
            testonly = True,
            main_module = "ic.ledare.layout.check",
            deps = [":" + library, "//ic/ledare/layout:check", "//ic/ledare/pdk:" + pdk],
            tags = ["manual"],
            visibility = private,
        )
        requirements_file = requirements[pdk]
        simulation_pool(
            name = pool,
            testonly = True,
            runner = ":" + plan_tool,
            args = [
                "symmetry-plan",
                "--pdk=" + pdk,
                "--generator=" + _module(package, generator_module) + ":" + generator_function,
                "--spec=" + _module(package, spec_module) + ":" + spec_class,
            ],
            parameters_file = parameters_file,
            requirements_file = requirements_file,
            circuit = circuit,
            extracted = extracted,
            models = "//ic/ledare/pdk:" + pdk + "_simulation",
            model_root = "//ic/ledare/pdk:" + pdk + "_root",
            stages = _SYMMETRY_STAGES,
            planning_batches = 1,
            timeout = symmetry_batch_timeout,
            tags = ["manual"],
            visibility = private,
        )
        simulation_labels = []
        for group in ["manifest"] + ["results_%d" % stage for stage in range(_SYMMETRY_STAGES)]:
            label = pool + "_" + group
            native.filegroup(name = label, testonly = True, srcs = [":" + pool], output_group = group, tags = ["manual"])
            simulation_labels.append(":" + label)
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
                "--parameters-file=$(rlocationpath " + parameters_file + ")",
                "--requirements-file=$(rlocationpath " + requirements_file + ")",
                "--simulation-manifest=$(rlocationpath " + simulation_labels[0] + ")",
            ] + ["--simulation-results=$(rlocationpath " + label + ")" for label in simulation_labels[1:]] + known_mismatches_args(_read_by("symmetry", known_mismatches.get(pdk, {}))),
            data = [extracted, circuit, parameters_file, requirements_file] + simulation_labels,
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
                "--parameters-file=$(rlocationpath " + parameters_file + ")",
                "--pdk=" + pdk,
                "@$(rlocationpath :" + tested + ")",
            ] + known_mismatches_args(_read_by("matching", known_mismatches.get(pdk, {}))),
            data = [parameters_file, ":" + tested],
            deps = [
                ":" + library,
                "//ic/ledare/layout:matching",
                "//ic/ledare/pdk:" + pdk + "_descriptor",
            ],
        )

def _in_package(package, path):
    """`path`, a file's path in `package`, as a label; a label as it is."""
    if path.startswith(("//", "@", ":")):
        return path
    return "//" + package + ":" + path

def layout_golden_test(
        name,
        block,
        layout,
        parameters_files,
        golden = None,
        changes = [],
        size = "small",
        shard_count = 1):
    """A golden test of what a layout generator draws.

    The test draws the layout from the parameters on each PDK of
    `parameters_files`, or, given `changes`, the variants that they make of
    the parameters' `ledare.MosfetSize` fields instead, and checks the
    drawings' hashes against the golden file and the fingers recognised in
    each layout against the schematic (ic/ledare/layout/block_golden.py).
    `bazel run` it with `-- --update` to write the file; `bazel run
    //ic/ledare/layout:golden_update` finds it by its tag, `layout_golden`,
    and updates it with the others. `ledare_block` makes one for a block's
    own parameters, `name_layout_golden`; a block's package makes one for
    another layout that it keeps, and ic/framework_tests one of the size
    variants of a block's layout. See "Changing what layout code draws" in
    ic/ledare/docs/layout.md.

    Args:
      name: the test.
      block: the library that holds the layout generator, e.g.
        "//ic/blocks/ota" or ":ota", whose package holds the layout's file.
      layout: the layout generator, as "module:function", where module is
        a file in the block's package without ".py".
      parameters_files: dict from PDK name to the parameter file: its path
        in the block's package, or a label, such as the block's built
        parameters (`//ic/blocks/ota:ota_<pdk>_parameters`).
      golden: the golden file's path in this package (default
        name.textproto); may include a subdirectory. It may not exist yet:
        the test then says how to write it.
      changes: the changes to the sizes whose variants the test draws in
        place of the parameters, names in CHANGES in block_golden.py (e.g.
        "fingers+1"); by default none, and the test draws the parameters.
      size: the test's size (default small).
      shard_count: shards that the entries are spread over, round-robin,
        before they are drawn (default 1).
    """
    package = native.package_name()
    block_package = native.package_relative_label(block).package
    layout_module, _, layout_function = layout.partition(":")
    labels = {pdk: _in_package(block_package, path) for pdk, path in parameters_files.items()}
    golden_file = golden or name + ".textproto"
    found = native.glob([golden_file], allow_empty = True)
    py_test(
        name = name,
        size = size,
        shard_count = shard_count,
        main_module = "ic.ledare.layout.block_golden",
        args = [
            "--layout=" + _module(block_package, layout_module) + ":" + layout_function,
            "--source=" + package + "/" + golden_file,
            "--target=//" + package + ":" + name,
        ] + [
            "--parameters-file=" + pdk + "=$(rlocationpath " + label + ")"
            for pdk, label in labels.items()
        ] + ["--changes=" + change for change in changes] + [
            "--golden=$(rlocationpath " + file + ")"
            for file in found
        ],
        data = list(labels.values()) + found,
        deps = [
            block,
            "//ic/ledare/layout:block_golden",
        ] + ["//ic/ledare/pdk:" + pdk + "_descriptor" for pdk in labels],
        tags = ["layout_golden"],
    )

def _explain_args(package, layouts, parameters_files):
    """The explain binary's arguments, and the modules of `layouts`.

    The arguments name the first of `layouts`, each "module:function" in
    `package`, and the parameter file of each PDK in `parameters_files`, a
    label.
    """
    modules = [_module(package, m) + ":" + f for m, f in [entry.split(":") for entry in layouts]]
    args = ["--layout=" + modules[0]] + [
        "--parameters-file=" + pdk + "=$(rlocationpath " + parameters_file + ")"
        for pdk, parameters_file in parameters_files.items()
    ]
    return args, modules

def picture_explain(name, layout, parameters_files, deps):
    """A binary that explains a block's routing picture.

    It prints what each element of the picture expands to, and the rows'
    contacts, on one PDK, then what the picture means differently on each
    PDK of `parameters_files`; see ic/ledare/docs/pictures.md. Its test is a
    test of Ledare, which `picture_explain_test` declares in
    ic/framework_tests.

    Args:
      name: the binary, `<block>_picture_explain` by convention.
      layout: the picture's layout generator, as "module:function" in this
        package. `bazel run :<name> -- --layout=<module.path:function>`
        explains another.
      parameters_files: the parameter file for each PDK, a path or a
        label, such as the block's built parameters
        (`:<block>_<pdk>_parameters`). The first PDK is explained in full
        unless `-- --pdk=<pdk>` says otherwise; every PDK's picture is
        expanded to compare them.
      deps: the library that holds the layout generator.
    """
    args, _ = _explain_args(native.package_name(), [layout], parameters_files)
    py_binary(
        name = name,
        main_module = "ic.ledare.layout.routing.pictures.explain",
        args = args,
        data = list(parameters_files.values()),
        deps = deps + ["//ic/ledare/layout/routing/pictures:explain"] + [
            "//ic/ledare/pdk:" + pdk + "_descriptor"
            for pdk in parameters_files
        ],
    )

def picture_explain_test(name, block, layout, parameters_files, also = [], deps = []):
    """A test, for ic/framework_tests, that a block's pictures explain.

    The explain binary's main, run for each PDK of `parameters_files`, and
    for `layout` and each of `also`, prints every part of its explanation,
    with no claim that the contacts contradict and no statement of a
    technique that doesn't hold
    (ic/ledare/layout/routing/pictures/explain_check.py).

    Args:
      name: the test, `<block>_picture_explain_test` by convention.
      block: the block's library, e.g. "//ic/blocks/ota", whose package
        holds the layouts.
      layout: the picture's layout generator, as "module:function" in the
        block's package, as for picture_explain.
      parameters_files: the parameter file for each PDK: a path in the
        block's package, or a label, such as the block's built parameters
        (`//ic/blocks/ota:ota_<pdk>_parameters`).
      also: the block's other picture layouts, as `layout`.
      deps: further libraries that hold the layouts.
    """
    package = native.package_relative_label(block).package
    labels = {pdk: _in_package(package, path) for pdk, path in parameters_files.items()}
    args, modules = _explain_args(package, [layout] + also, labels)
    py_test(
        name = name,
        size = "small",
        main_module = "ic.ledare.layout.routing.pictures.explain_check",
        args = args + ["--also=" + other for other in modules[1:]],
        data = list(labels.values()),
        deps = [block] + deps + ["//ic/ledare/layout/routing/pictures:explain_check"] + [
            "//ic/ledare/pdk:" + pdk + "_descriptor"
            for pdk in labels
        ],
    )
