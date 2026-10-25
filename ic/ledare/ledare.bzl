"""Bazel macros for Ledare blocks."""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("@rules_python//python:py_cc_link_params_info.bzl", "PyCcLinkParamsInfo")
load("@rules_python//python:py_info.bzl", "PyInfo")
load("@rules_python//python:py_library.bzl", "py_library")
load("@rules_python//python:py_test.bzl", "py_test")
load("//ic/ledare/layout:layout.bzl", "LedareExtractionInfo", "LedareLayoutInfo", "LedareLvsInfo", "block_layout", "extracted_netlist", "layout_extraction", "layout_gds", "layout_lvs", "layout_process")
load("//ic/ledare/pdk:pdks.bzl", "PDKS")
load("//ic/ledare/spec:simulation.bzl", "SimulationsInfo", "block_arguments", "spec_simulations", "symmetry_simulations", _simulation_schedule = "simulation_schedule")
load(":block_info.bzl", "LedareBlockInfo", "check_layout", "check_process")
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

def _children_of(targets):
    """The children that `targets` name, as LedareBlockInfo has them.

    Args:
      targets: Dict from a field of the parent's parameters to the child's
        target, a block's `name`, which returns its LedareBlockInfo.

    Returns:
      A dict from each field to a struct of the child's `block`, its label,
      `generator`, "module:function", `processes` and `parameters_files`,
      a dict from each process to the File of its built parameters there,
      as its own LedareBlockInfo has them.
    """
    children = {}
    for field, target in targets.items():
        info = target[LedareBlockInfo]
        children[field] = struct(
            block = info.block,
            generator = info.generator,
            parameters_files = info.parameters_files,
            processes = info.processes,
        )
    return children

def _child_arguments(children, pdk, path):
    """The `--child` arguments of `children` on `pdk`, and their files.

    Each is `--child=<field>|<label>|<generator>|<path>`, which
    ic/ledare/child.py reads. It fails if a child has no parameters on
    `pdk`, naming the processes that it has.

    Args:
      children: Dict from a field to its child, as `_children_of` gives it.
      pdk: The process.
      path: The function that gives a File's path as the tool finds it.

    Returns:
      A struct of `args`, a list of arguments, and `files`, the children's
      parameter files on `pdk`.
    """
    args = []
    files = []
    for field, child in children.items():
        check_process(child, pdk)
        file = child.parameters_files[pdk]
        args.append("--child=%s|%s|%s|%s" % (field, child.block, child.generator, path(file)))
        files.append(file)
    return struct(args = args, files = files)

def _path(file):
    """`file`'s path in the execution root, as an action's argument."""
    return file.path

def _variant_block(ctx, pdk):
    """The LedareBlockInfo of a variant's block, `ctx.attr.block`, checked.

    A variant's targets are a complete block's, with a spec and a layout,
    on the block's processes, so its block must have both and `pdk` must be
    one of its processes. A block that is work in progress, which may lack a
    spec, is refused also where a variant reaches it as `name_library`
    rather than `name`, which fails to build. Each rule that builds a
    variant's files from its block calls this first.

    Args:
      ctx: The rule's context, whose `block` is the variant's block.
      pdk: The process.

    Returns:
      The block's LedareBlockInfo.
    """
    info = ctx.attr.block[LedareBlockInfo]
    if not info.spec:
        fail("%s has no spec, as it is work in progress, so it has no variants: a variant's checks are a complete block's" % info.block)
    check_layout(info)
    if pdk not in info.processes:
        fail("%s: a variant's processes are its block's, and %s has no parameters on %s, only on %s" % (ctx.label, info.block, pdk, ", ".join(info.processes)))
    return info

def _block_parameters_impl(ctx):
    if bool(ctx.attr.children) == bool(ctx.attr.block):
        fail("%s takes the children's targets, `children`, or a variant's block, `block`, not %s" % (
            ctx.label,
            "both" if ctx.attr.block else "neither",
        ))
    pdk = ctx.attr.pdk
    out = ctx.actions.declare_file(ctx.label.name + ".textproto")
    inputs = []
    if ctx.attr.block:
        # A variant's: over its block's built parameters on the process,
        # with the block's merger, generator and children, from its
        # LedareBlockInfo.
        if ctx.attr.generator or ctx.attr.merger:
            fail("%s: a variant's parameters take the generator and the merger from its block's LedareBlockInfo" % ctx.label)
        info = _variant_block(ctx, pdk)
        children = info.children
        merger = info.parameters_merger
        generator = info.generator
        base = info.parameters_files[pdk]
        inputs.append(base)
        variant = ["--variant-of=" + info.block, "--base=" + base.path]

        # Outside the package of the block whose parameters message it is,
        # its owner, a variant sets only what that block exposes: a variant
        # of a variant, or of an alias, is compared with the owner, not with
        # the target that it names.
        owner = Label(info.owner)
        if (owner.repo_name, owner.package) != (ctx.label.repo_name, ctx.label.package):
            variant.append("--exposed-by=" + info.owner)
    else:
        children = _children_of(ctx.attr.children)
        merger = ctx.attr.merger[DefaultInfo].files_to_run if ctx.attr.merger else None
        generator = ctx.attr.generator
        variant = []
        if not generator:
            fail("%s needs the parent's generator, `generator`" % ctx.label)
    if not merger:
        fail("%s needs the merger that imports the parent's code, `merger`" % ctx.label)
    passed = _child_arguments(children, pdk, _path)
    arguments = [
        "--generator=" + generator,
        "--values=" + ctx.attr.values,
        "--source=" + ctx.attr.source,
        "--out=" + out.path,
    ] + variant
    inputs += passed.files
    if ctx.file.file:
        arguments.append("--file=" + ctx.file.file.path)
        inputs.append(ctx.file.file)
    ctx.actions.run(
        executable = merger,
        arguments = arguments + passed.args,
        inputs = inputs,
        outputs = [out],
        mnemonic = "LedareParameters",
        progress_message = "Building the parameters of %{label}" if ctx.attr.block else "Filling in the children of %{label}",
    )
    return [DefaultInfo(files = depset([out]), data_runfiles = ctx.runfiles(files = [out]))]

# A parent's parameters on a process, `<name>.textproto` (in `rules_for_tests`
# as `block_parameters`): its parameter file
# with its values merged over it, as a block's are, and each field of its
# children filled in from that child's built parameters on the process,
# from the child's LedareBlockInfo, given the children's targets. Or a
# variant's (`ledare_variant`), given its block's target: the block's built
# parameters on the process, with the variant's file and values merged over
# them by the block's merger, and the block's children's fields filled in
# again, all of which the block's LedareBlockInfo names; outside the block's
# package of the block whose parameters message it is, `--exposed-by`.
# Depending on the children's `name`s, it fails to build, with the reason,
# for a child known to fail post-layout, and for a child without parameters
# on the process; a variant's, for a block that is work in progress or
# without a layout, or without parameters on the process (`_variant_block`). The merger fails if the
# parent's file or values set a child's field, or a variant's a field that
# it may not set (ic/ledare/merged_parameters.py). In the runfiles of what
# has it in its `data`, as a genrule's outputs are.
_block_parameters = rule(
    implementation = _block_parameters_impl,
    attrs = {
        # A variant's block, whose LedareBlockInfo gives the parameters that
        # the variant's merge over, the generator, the merger and the
        # children; or else `children`, `generator` and `merger`.
        "block": attr.label(providers = [LedareBlockInfo]),
        # Dict from a field of the parent's parameters message to the
        # target of the child that fills it in, a block's `name`.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
        # The parent's (or the variant's) parameter file on the process, if
        # it has one.
        "file": attr.label(allow_single_file = [".textproto"]),
        # With `children`, the parent's generator, "module:function" with
        # the module's dotted path, whose parameters message the file has.
        "generator": attr.string(),
        # With `children`, the binary that builds the file, which imports
        # the parent's code and its children's: its `name_merged_parameters`.
        "merger": attr.label(cfg = "exec", executable = True),
        "pdk": attr.string(mandatory = True),
        # What the file's header and errors name: the parent and the process.
        "source": attr.string(mandatory = True),
        # The parent's values on the process, as json.encode gives them.
        "values": attr.string(default = "{}"),
    },
)

def _block_impl(ctx):
    if len(ctx.attr.deps) != 1:
        fail("%s forwards one library, not %d" % (ctx.label, len(ctx.attr.deps)))
    code = ctx.attr.deps[0]

    # A variant's `deps` is its block's target, which it forwards as a
    # block forwards its code, and whose LedareBlockInfo gives what the
    # variant shares with the block: its code's entry points and binaries,
    # and its children. Its built files and loading-time facts are its own.
    base = code[LedareBlockInfo] if LedareBlockInfo in code else None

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

    if base:
        shared = base
    else:
        for attribute in ("generator", "parameters_merger", "stages", "symmetry_timeout"):
            if not getattr(ctx.attr, attribute):
                fail("%s: a block's `name` states its %s, which only a variant's takes from its block" % (ctx.label, attribute))
        shared = struct(
            children = _children_of(ctx.attr.children),
            generator = ctx.attr.generator,
            layout = ctx.attr.layout or None,
            layout_generator = _files_to_run(ctx.attr.layout_generator),
            parameters_merger = _files_to_run(ctx.attr.parameters_merger),
            requirements_checker = _files_to_run(ctx.attr.requirements_checker),
            spec = ctx.attr.spec or None,
        )

    # A variant takes its block's schedules unless it states its own.
    simulations = base.simulations if base and not ctx.attr.stages else simulation_schedule(
        stages = ctx.attr.stages,
        planning_batches = ctx.attr.planning_batches,
        timeout = ctx.attr.timeout,
    )
    symmetry_simulations = base.symmetry_simulations if base and not ctx.attr.symmetry_timeout else simulation_schedule(
        stages = _SYMMETRY_STAGES,
        planning_batches = 1,
        timeout = ctx.attr.symmetry_timeout,
    )

    # Nothing here reaches the runfiles of what depends on the block: a
    # check that needs a file gets it from this provider, as the matching
    # test gets the parameter files of the blocks that it knows as drawn by
    # their own tests (_matching_arguments).
    providers.append(LedareBlockInfo(
        block = ctx.attr.block,
        children = shared.children,
        owner = base.owner if base else ctx.attr.block,
        generator = shared.generator,
        layout = shared.layout,
        layout_generator = shared.layout_generator,
        known_mismatches = {pdk: json.decode(groups) for pdk, groups in ctx.attr.known_mismatches.items()},
        parameters_files = {pdk: _single_file(target) for pdk, target in ctx.attr.parameters_files.items()},
        parameters_merger = shared.parameters_merger,
        processes = ctx.attr.processes,
        requirements_checker = shared.requirements_checker,
        requirements_files = {pdk: _single_file(target) for pdk, target in ctx.attr.requirements_files.items()},
        simulations = simulations,
        spec = shared.spec,
        symmetry_simulations = symmetry_simulations,
    ))
    return providers

# A block's `name` (or `name_library`, for a known post-layout failure): its
# code, which it forwards, and LedareBlockInfo, which `ledare_block` fills
# in; or a variant's, which forwards its block's target and takes what it
# shares with the block from the block's LedareBlockInfo
# (`ledare_variant`). See LedareBlockInfo in block_info.bzl for each value.
_block = rule(
    implementation = _block_impl,
    attrs = {
        "block": attr.string(mandatory = True),
        # Dict from a field of the block's parameters to its child's
        # target, a block's `name`, for a parent. Not a variant's: its
        # block's are its own.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
        # The block's code, `name_code`, or a variant's block's target: a
        # list of one, under the name that the aspects which follow a
        # library's dependencies (ty's, and _depended_on) follow.
        "deps": attr.label_list(mandatory = True, providers = [PyInfo]),
        # The entry points and binaries of a block's code, which a variant
        # takes from its block.
        "generator": attr.string(),
        # Dict from process to `known_mismatches` there, as json.encode
        # gives it: an attribute's encoding of nested dicts, not a file
        # format.
        "known_mismatches": attr.string_dict(),
        "layout": attr.string(),
        "layout_generator": attr.label(cfg = "exec", executable = True),
        "parameters_files": attr.string_keyed_label_dict(allow_files = [".textproto"], mandatory = True),
        "parameters_merger": attr.label(cfg = "exec", executable = True),
        "planning_batches": attr.int(),
        "processes": attr.string_list(mandatory = True),
        # Without a spec, none: a block that is work in progress may lack
        # one, and then has no requirements.
        "requirements_checker": attr.label(cfg = "exec", executable = True),
        "requirements_files": attr.string_keyed_label_dict(allow_files = [".textproto"]),
        "spec": attr.string(),
        # The schedules, which a variant that states none takes from its
        # block: 0 for none.
        "stages": attr.int(),
        "symmetry_timeout": attr.int(),
        "timeout": attr.int(),
    },
)

def _variant_requirements_impl(ctx):
    pdk = ctx.attr.pdk
    info = _variant_block(ctx, pdk)
    out = ctx.actions.declare_file(ctx.label.name + ".textproto")
    base = info.requirements_files[pdk]
    arguments = [
        "--spec=" + info.spec,
        "--variant-of=" + info.block,
        "--base=" + base.path,
        "--source=" + ctx.attr.source,
        "--out=" + out.path,
    ]
    inputs = [base]
    if ctx.file.file:
        arguments.append("--file=" + ctx.file.file.path)
        inputs.append(ctx.file.file)
    if ctx.attr.values:
        arguments.append("--values=" + ctx.attr.values)
    ctx.actions.run(
        executable = info.requirements_checker,
        arguments = arguments,
        inputs = inputs,
        outputs = [out],
        mnemonic = "LedareRequirements",
        progress_message = "Checking the requirements of %{label}",
    )
    return [DefaultInfo(files = depset([out]), data_runfiles = ctx.runfiles(files = [out]))]

# A variant's requirements on a process, `<name>.textproto`: its block's
# built requirements there, with the variant's file and values merged over
# them, which may change any requirement, and checked by the block's
# `name_requirements_check` (ic/ledare/requirements.py), which the rule
# reads from the block's LedareBlockInfo, as `_block_parameters` builds a
# variant's parameters. In the runfiles of what has it in its `data`, as a
# genrule's outputs are.
_variant_requirements = rule(
    implementation = _variant_requirements_impl,
    attrs = {
        # The variant's block's target, its `name`.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The variant's requirement file on the process, if it has one.
        "file": attr.label(allow_single_file = [".textproto"]),
        "pdk": attr.string(mandatory = True),
        # What the file's header and errors name: the variant and the
        # process.
        "source": attr.string(mandatory = True),
        # The variant's values on the process, as json.encode gives them,
        # or "" for none.
        "values": attr.string(),
    },
)

_DependedOnInfo = provider(
    doc = "The blocks that a target depends on, by their LedareBlockInfo.",
    fields = {
        "blocks": "Depset of (layout, PDK, parameter File) tuples.",
        "codes": "Depset of (label, owner, generator, modules) tuples.",
    },
)

def _modules(target):
    """The dotted modules of `target`'s own Python sources, its PyInfo's."""
    return tuple([
        file.short_path.removesuffix(".py").replace("/", ".")
        for file in target[PyInfo].direct_original_sources.to_list()
        if file.extension == "py" and not file.short_path.startswith("../")
    ])

def _depended_on_impl(target, ctx):
    # What a block's own tests draw its layout from: for the matching tests
    # of the blocks that place it, which leave to its own test what the cell
    # that that test draws falls short of by itself (see
    # ic/ledare/layout/matching.py). And whose code a block is, its declared
    # generator and the modules of its sources: for the children tests of
    # the blocks that depend on it (ic/ledare/children.py).
    direct = []
    codes = []
    if LedareBlockInfo in target:
        info = target[LedareBlockInfo]
        if info.layout:
            direct = [(info.layout, pdk, file) for pdk, file in info.parameters_files.items()]
        codes = [(info.block, info.owner, info.generator, _modules(target))]
    transitive = []
    transitive_codes = []
    for attribute in ("deps", "data"):
        value = getattr(ctx.rule.attr, attribute, [])
        if type(value) == "list":
            transitive += [dep[_DependedOnInfo].blocks for dep in value if _DependedOnInfo in dep]
            transitive_codes += [dep[_DependedOnInfo].codes for dep in value if _DependedOnInfo in dep]

    # A block's own after those of the blocks that its code depends on.
    return [_DependedOnInfo(
        blocks = depset(transitive = transitive + [depset(direct)]),
        codes = depset(transitive = transitive_codes + [depset(codes)]),
    )]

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

# What Python's `str.splitlines()`, with which argparse reads a file of
# arguments, breaks a line at, by name. A Starlark string is bytes, so the
# last three are their UTF-8 encodings.
_LINE_BREAKS = {
    "\n": "a line feed",
    "\013": "a line tabulation",
    "\014": "a form feed",
    "\r": "a carriage return",
    "\034": "a file separator",
    "\035": "a group separator",
    "\036": "a record separator",
    "\302\205": "a next line (U+0085)",
    "\342\200\250": "a line separator (U+2028)",
    "\342\200\251": "a paragraph separator (U+2029)",
}

def _arguments_file(ctx, args):
    """Writes `args` to `<label>.args`, one a line; returns the File.

    A runner reads such a file as `@<its path in the runfiles>`, with
    argparse, which splits it with `str.splitlines()`. A line can't carry an
    argument that is empty or has any character that that breaks a line at
    (`_LINE_BREAKS`), and the runner would read one that starts with `@` as
    the path of another file of arguments, from its working directory, so
    each fails the build.
    """
    for arg in args:
        problem = None
        breaks = [name for character, name in _LINE_BREAKS.items() if character in arg]
        if not arg:
            problem = "is empty"
        elif breaks:
            problem = "is more than a line: it has %s" % breaks[0]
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

def _processes(name, attributes, variant = False):
    """The processes of a block or a variant, from its attributes.

    It checks the attributes that are keyed by process first.
    `attributes` is a dict from each attribute's name to its value:
    `parameters_files` and `parameters`, whose keys are a block's
    processes, in the order of `parameters_files`, and `requirements_files`
    and `requirements`; a variant's processes are
    the keys of all four, in that order. Each key must be a PDK of
    Ledare's, and each value of `parameters` and `requirements` a dict.
    """
    for attribute in ("parameters", "requirements"):
        inline = attributes.get(attribute, {})
        if type(inline) != "dict":
            fail("%s: %s's %s is a %s, not a dict from PDK name to a dict of values" % (attribute, name, attribute, type(inline)))
        for pdk, values in inline.items():
            if type(values) != "dict":
                fail("%s: %s's %s on %s is a %s, not a dict of values" % (attribute, name, attribute, pdk, type(values)))

    # A misspelled PDK would be a process of its own, and the one meant
    # would keep its file's values.
    for attribute, by_pdk in attributes.items():
        for pdk in by_pdk:
            if pdk not in PDKS:
                fail("%s: %s names %s, which isn't a PDK of Ledare's (%s; ic/ledare/pdk/pdks.bzl)" % (attribute, name, pdk, ", ".join(PDKS)))

    # A variant's are the keys of its dictionaries, each one of its
    # block's, which its rules check.
    if variant:
        processes = []
        for attribute in ("parameters_files", "parameters", "requirements_files", "requirements"):
            processes += [pdk for pdk in attributes[attribute] if pdk not in processes]
        if not processes:
            fail("%s names no process: a variant's processes are the keys of its parameters_files, parameters, requirements_files and requirements, where {} keeps a process as its block has it" % name)
        return processes

    # The PDKs, which the parameters and requirements name, in the order of
    # `parameters_files`.
    parameters_files = attributes["parameters_files"]
    processes = list(parameters_files) + [pdk for pdk in attributes["parameters"] if pdk not in parameters_files]
    if not processes:
        fail("%s has no parameters on any PDK: parameters_files and parameters are empty" % name)
    return processes

def _check_children(name, children):
    """Fails unless `children` maps fields to targets, one target a field."""
    if type(children) != "dict":
        fail("children: %s's children is a %s, not a dict from a field of its parameters to a block's target" % (name, type(children)))
    for field, target in children.items():
        if type(field) != "string" or type(target) != "string":
            fail("children: %s's children maps %r to %r: a field of its parameters, a message, is filled in by one block's target, its label" % (name, field, target))

def _distinct(labels):
    """`labels` without repeats, each by its first spelling.

    A list of labels in an attribute must have none: `":inverter"` and
    `"//ic/blocks/buffer:inverter"` are one label in that package.
    """
    found = {}
    for label in labels:
        key = str(native.package_relative_label(label))
        if key not in found:
            found[key] = label
    return found.values()

def _check_known(name, processes, layout, known_postlayout_failures, known_asymmetries, known_mismatches, known_undeclared_instances):
    """Fails unless the known failures of a block or a variant hold reasons.

    Each is on one of its processes, where it has a layout but for an
    undeclared instance, with a reason that isn't blank: a reason is what a
    known failure claims, and what `name_<pdk>_gds` and `name` fail to
    build with.
    """
    for attribute, known in (
        ("known_postlayout_failures", known_postlayout_failures),
        ("known_asymmetries", known_asymmetries),
    ):
        for pdk, why in known.items():
            if not layout or pdk not in processes:
                fail("%s: %s has no layout on %s" % (attribute, name, pdk))
            if not why.strip():
                fail("%s: %s on %s: why is empty" % (attribute, name, pdk))
    for pdk, why in known_undeclared_instances.items():
        if pdk not in processes:
            fail("known_undeclared_instances: %s has no parameters on %s" % (name, pdk))
        if not why.strip():
            fail("known_undeclared_instances: %s on %s: why is empty" % (name, pdk))
    for pdk, groups in known_mismatches.items():
        if not layout or pdk not in processes:
            fail("known_mismatches: %s has no layout on %s" % (name, pdk))
        for group, rules in groups.items():
            for rule, why in rules.items():
                if not why.strip():
                    fail("known_mismatches: %s on %s: %s falls short of %s, but why is empty" % (name, pdk, group, rule))

def _library(name, package, visibility, known_postlayout_failures, work_in_progress = None):
    """The target that returns the LedareBlockInfo of a block or a variant.

    It is `name`, unless the block is known to fail post-layout, or is work
    in progress: it isn't finished, so no other block may build on it, which
    would hide what only its BUILD file records. `name` is then a target
    that fails to build, giving the reason, and this is `name_library`,
    which only its package and scratch code can use.

    Returns:
      The target's name and its visibility.
    """
    unfinished = []
    if known_postlayout_failures:
        unfinished.append("is known to fail its spec post-layout (%s), so no other block can use it until that is fixed; see known_postlayout_failures in its BUILD.bazel" % (
            "; ".join(["%s: %s" % (pdk, why) for pdk, why in sorted(known_postlayout_failures.items())])
        ))
    if work_in_progress != None:
        unfinished.append("is work in progress (%s), so no other block can use it until it is complete; see work_in_progress in its BUILD.bazel" % work_in_progress)
    if not unfinished:
        return name, visibility
    library = name + "_library"
    _unusable(
        name = name,
        reason = "//%s:%s %s. (Scratch code can use :%s.)" % (
            package,
            name,
            "; and it ".join(unfinished),
            library,
        ),
        # Not built by `bazel build //...`, only by what needs it.
        tags = ["manual"],
        visibility = visibility,
    )
    return library, ["//scratch:__subpackages__"]

def ledare_block(
        name,
        srcs,
        generator,
        spec = None,
        parameters_files = {},
        requirements_files = {},
        parameters = {},
        requirements = {},
        layout = None,
        known_postlayout_failures = {},
        known_asymmetries = {},
        known_mismatches = {},
        children = {},
        known_undeclared_instances = {},
        work_in_progress = None,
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
      is known to fail its spec post-layout on any PDK, or is work in
      progress, it is instead a target that fails to build, giving the
      reason, so that no other block can use it; the block is then
      `name_library`, which only the block's own package and scratch code
      (`//scratch/...`) can use.
    * `name_code`: the py_library of the block's code, private to the
      package, which `name` forwards, and which the binaries that its
      LedareBlockInfo names import (the layout generator, and the tools
      that build the block's parameters and requirements): `name` depends
      on them, so they can't depend on it.
    * `name_<pdk>`: for each of the block's PDKs, the keys of
      `parameters_files` and `parameters`, unless the block has no spec, a
      test that builds the block for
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
      of `parameters` merged over it, and a parent's children's filled in,
      `name_<pdk>_parameters.textproto` (see ic/ledare/merged_parameters.py),
      or else an alias of the file. A test or binary that reads the block's
      parameters gets this file from BUILD (`built_parameters`).
    * `name_<pdk>_children`: for each PDK, a test that the block's
      schematic and the benches of its spec place other blocks' modules
      only at its children's parameters, so for a block that names no
      children, none (see ic/ledare/children.py), but for the PDKs of
      `known_undeclared_instances`. It simulates nothing: it builds each
      measurement's first stage at each condition, and the operating point
      at the nominal one, so a later stage, or an operating point at
      another condition, must not place a block that these don't. A rule
      writes its arguments
      (`name_<pdk>_children_arguments`) from the LedareBlockInfo of `name`,
      which names the children, and of the blocks that it depends on.
    * `name_purity`: a test that the block's code has no side effects.
    * `name_sweep`: a binary that checks variants of the block's parameters
      against its spec, through layout and post-layout simulation if the
      block has a layout. See ic/ledare/docs/sweeps.md. A rule writes its
      arguments (`name_sweep_arguments`) from the LedareBlockInfo of
      `name`, or of `name_library`.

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
      textproto to the test's undeclared outputs. Rules build its
      simulations (`name_<pdk>_symmetry_simulations`), which its own
      program plans (`name_<pdk>_symmetry_plan_tool`), and its arguments
      (`name_<pdk>_symmetry_arguments`) from the LedareBlockInfo of `name`
      and the layout's LedareLayoutInfo.
    * `name_<pdk>_matching`: a test that the layout does what the geometric intents of
      the schematic's matched groups ask of it, and of the blocks it places,
      measured from the drawn cell's transistor fingers (see
      ic/ledare/layout/matching.py), but for the rules that
      `known_mismatches` lists. It writes a MatchingReport textproto to the
      test's undeclared outputs. A placed block's shortfall that the cell
      its own matching test draws has by itself is that test's; the test
      knows those cells from the layout and parameters of every block that
      the block depends on. A rule writes its arguments
      (`name_<pdk>_matching_arguments`) from the LedareBlockInfo of `name`
      and of those blocks.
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
      write the file (which leaves a failure for fingers as it is). A rule
      writes its arguments (`name_layout_golden_arguments`) from the
      LedareBlockInfo of `name`. See `layout_golden_test`, and "Changing
      what layout code draws" in ic/ledare/docs/layout.md.

    Args:
      name: Name of the block.
      srcs: The block's own Python files: its spec, and its generator, bench
        and layout generator unless another block's library in `deps`
        provides them. Each file is in one block's `srcs`.
      generator: The schematic generator, as "module:function", where module
        is a file in this package without ".py", e.g. "inverter:inverter".
      spec: The spec class, as "module:Class", e.g. "inverter_spec:InverterSpec";
        None only for a block that is `work_in_progress`.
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
        groups and rules stay checked. Each entry reaches its test as a
        line of the test's arguments, which a rule writes from the block's
        LedareBlockInfo, so a reason may hold any character but those at
        which Python's `str.splitlines()` breaks a line (a line feed, a
        carriage return, U+2028 and others; `_LINE_BREAKS`), which fail
        the build.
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
      children: Dict from a field of the block's parameters message, a
        message of another block's parameters, to the target of the block
        that it places with them, its `name`, e.g. `{"comparator":
        "//ic/blocks/strongarm"}`: the block's children. The build fills in
        each field, on each PDK, from the child's built parameters there
        (`name_<pdk>_parameters`), so the block's parameter files and
        `parameters` don't state it, and fails if they do; a block whose
        children's are all its parameters states `{}` on each of its PDKs
        in `parameters`, and each child must have parameters on each of
        them. The children are among the block's dependencies, so one that
        is known to fail post-layout fails `name`, with its reason, and in
        its LedareBlockInfo, and the children test (`name_<pdk>_children`)
        checks that the schematic and the benches place other blocks'
        modules only so. A field is one message: a repeated field or a map
        can't be named by one target.
      work_in_progress: Why the block is work in progress, which mustn't
        be blank, or None for a complete block. Such a block may lack a
        `spec`, and then has no spec checks, before or after layout, no
        requirements and no sweep, but every other check; and `name` fails
        to build, giving the reason, so that no other block can use it until
        it is complete, as for `known_postlayout_failures`.
      known_undeclared_instances: Dict from PDK name to why the block is
        known to place another block's module at parameters that none of
        its children has on that PDK, which mustn't be blank: a parent that
        can't name its children's targets yet. Its `name_<pdk>_children`
        test is tagged "manual", so that `bazel test //...` skips it until
        the parent names them; it can still be run by name.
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
    processes = _processes(name, {
        "parameters": parameters,
        "parameters_files": parameters_files,
        "requirements": requirements,
        "requirements_files": requirements_files,
    })
    _check_children(name, children)
    package = native.package_name()
    generator_module, _, generator_function = generator.partition(":")
    if work_in_progress != None and not work_in_progress.strip():
        fail("work_in_progress: %s: why is empty" % name)
    if not spec:
        if work_in_progress == None:
            fail("spec: %s has no spec; only a block that is work in progress (work_in_progress) may lack one" % name)
        if requirements_files or requirements:
            fail("requirements_files and requirements: %s has no spec, whose requirements message they would be" % name)
    spec_module, _, spec_class = (spec or "").partition(":")
    layout_module, _, layout_function = (layout or "").partition(":")
    layout_reference = _module(package, layout_module) + ":" + layout_function

    _check_known(name, processes, bool(layout), known_postlayout_failures, known_asymmetries, known_mismatches, known_undeclared_instances)

    required = sorted({pdk: None for pdk in list(requirements_files) + list(requirements)})
    if required and required != sorted(processes):
        fail("requirements_files and requirements: %s has parameters on %s, but requirements on %s" % (
            name,
            ", ".join(sorted(processes)),
            ", ".join(required),
        ))

    # Each PDK's parameters, which every target of the block uses and tests
    # and binaries read (see `built_parameters`).
    code = ":" + name + "_code"
    parameters_files = _merged_parameters(name, package, generator, processes, parameters_files, parameters, code, children)

    library, library_visibility = _library(name, package, visibility, known_postlayout_failures, work_in_progress)

    # The block's code, which `name` forwards, and which the binaries that
    # `name` names import: `name` depends on them, so they can't depend on
    # it. A parent's children are among its dependencies, so that one known
    # to fail post-layout fails the parent's `name`, with its reason.
    py_library(
        name = name + "_code",
        srcs = srcs,
        deps = _distinct(deps + list(children.values())) + _FRAMEWORK_DEPS + (["//ic/ledare/layout"] if layout else []),
        visibility = ["//visibility:private"],
    )

    # Other packages use the block's code through `name`, not its files.
    native.exports_files(srcs, visibility = ["//visibility:private"])

    requirement_targets = _requirements(name, package, spec, processes, requirements_files, requirements) if spec else {}
    schedule = simulations or simulation_schedule()

    # The layout generator, which the layout's rule runs: it imports the
    # block's code from `code`, as LedareBlockInfo names it (see
    # `name_code`).
    if layout:
        py_binary(
            name = name + "_layout_generator",
            main_module = "ic.ledare.layout.generate",
            deps = [
                code,
                "//ic/ledare/layout:generate",
            ] + ["//ic/ledare/pdk:" + pdk + "_descriptor" for pdk in parameters_files],
            visibility = ["//visibility:private"],
        )

    # The block: its code, and what its checks are built from.
    _block(
        name = library,
        deps = [code],
        block = "//%s:%s" % (package, name),
        children = children,
        generator = _module(package, generator_module) + ":" + generator_function,
        spec = _module(package, spec_module) + ":" + spec_class if spec else "",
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
        requirements_checker = ":" + name + "_requirements_check" if spec else None,
        parameters_merger = ":" + name + "_merged_parameters",
        visibility = library_visibility,
    )

    # Every check of the block, and its sweep, made from the block's target
    # and what is chosen here, when BUILD files load, as a variant's are made
    # in any package (`ledare_variant`).
    _block_checks(
        name = name,
        block = ":" + library,
        processes = processes,
        layout = bool(layout),
        spec = bool(spec),
        golden = layout_golden or name + "_layout_golden.textproto",
        size = size,
        shard_count = shard_count,
        known_postlayout_failures = known_postlayout_failures,
        known_asymmetries = known_asymmetries,
        known_undeclared_instances = known_undeclared_instances,
    )

    # The block's own sources have no side effects.
    py_test(
        name = name + "_purity",
        size = "small",
        main_module = "ic.ledare.lint.purity",
        args = ["$(rootpaths " + src + ")" for src in srcs],
        data = srcs,
        deps = ["//ic/ledare/lint:purity"],
    )

def ledare_variant(
        name,
        block,
        parameters_files = {},
        requirements_files = {},
        parameters = {},
        requirements = {},
        known_postlayout_failures = {},
        known_asymmetries = {},
        known_mismatches = {},
        known_undeclared_instances = {},
        size = "small",
        shard_count = 1,
        simulations = None,
        symmetry_batch_timeout = None,
        visibility = None,
        layout_golden = None):
    """A declared parameter set of a block, and every check of the block at it.

    A variant is the block at other parameters, or for a use with other
    requirements: the buffer's second stage, three times the inverter, is
    `ledare_variant(name = "inverter_x3", block = "//ic/blocks/inverter",
    ...)` in the buffer's package. It has the block's code, schematic,
    spec and layout generator, which it reads from the block's
    LedareBlockInfo, and parameters and requirements of its own, which
    merge over the block's on each process: the block's built file first,
    then the variant's file, then its dict, as `parameters` merges over a
    file in `ledare_block`. In the package of the block whose parameters
    message it is (its `owner`, also for a variant of a variant), a variant
    may set any parameter; elsewhere, only the fields that the block
    exposes, `[(ledare.variant) = true]` on the fields of its parameters
    message, which the build checks. It may change any requirement, and set
    none of the fields that the block's children fill in, which the build
    fills in from the block's children.

    Its targets are those of a block with a layout, with the same names,
    made from the variant's `name` as `ledare_block` makes a block's from
    its own (`name`, `name_<pdk>`, `name_<pdk>_parameters`,
    `name_<pdk>_requirements`, `name_<pdk>_children`, the layout's and its
    checks, `name_<pdk>_gds`, `name_layout_golden` and `name_sweep`; see
    `ledare_block`), but none of a block's code: no `name_code`, binaries
    or purity test. Its block must have a layout, or the variant fails to
    build, naming the block (`check_layout` in block_info.bzl).

    * `name` is a rule that forwards the block's target, so that what
      depends on the variant imports the block's code, and returns
      LedareBlockInfo, with the block's code's entry points and binaries,
      its children, and the variant's own files and known failures. If the
      variant is known to fail its spec post-layout on any PDK, `name`
      instead fails to build, giving the reason, and the variant is
      `name_library`, which only its own package and scratch code can use.
      A variant of a block that is known to fail post-layout, or is work
      in progress, fails to build, as the block's `name` does.
    * `name_<pdk>_parameters` and `name_<pdk>_requirements`, for each of
      its processes, are its parameters and requirements there, built by
      the block's own binaries, `name_merged_parameters` and
      `name_requirements_check`, from the block's built files and the
      variant's.

    Args:
      name: Name of the variant: what it is, such as `inverter_x3` or
        `current_mirror_ratio1`.
      block: The block's target, its `name`, e.g. "//ic/blocks/inverter".
      parameters_files: Dict from PDK name to a textproto that the
        variant's parameters merge over the block's there, as a sweep's
        variant merges (a scalar or a repeated field that it sets replaces
        the block's, and a message merges field by field), so that its
        `pins: []` sets nothing and leaves the block's values, where the
        dict's `{"pins": []}` empties them. The variant's
        processes are the keys of this, `parameters`, `requirements_files`
        and `requirements`, each one of the block's; `{}` keeps a process
        as the block has it.
      requirements_files: Dict from PDK name to a textproto that merges
        over the block's requirements there, as `parameters_files` over its
        parameters.
      parameters: Dict from PDK name to a dict of parameters that merge
        over the block's and the file's there, as `ledare_block`'s
        `parameters` merge over its file, e.g. `{"sky130A": {"wn": {"um":
        2.52}}}`.
      requirements: Dict from PDK name to a dict of requirements that merge
        over the block's and the file's there, as `parameters`.
      known_postlayout_failures: As `ledare_block`'s, for the variant: no
        reason is the block's, as each is a claim about its sizes.
      known_asymmetries: As `ledare_block`'s, for the variant.
      known_mismatches: As `ledare_block`'s, for the variant.
      known_undeclared_instances: As `ledare_block`'s, for the variant.
      size: Size of the spec checks (default small).
      shard_count: Shards of each spec check (default 1).
      simulations: simulation_schedule(...) options for the spec checks'
        pools, or None for the block's. Stated, they replace the block's
        whole schedule: what they leave out is Ledare's default, not the
        block's.
      symmetry_batch_timeout: Seconds for the symmetry test's planning and
        each calibration action, or None for the block's.
      visibility: Visibility of `name`, the variant.
      layout_golden: Golden file's path within the package (default
        name_layout_golden.textproto); may include a subdirectory.
    """
    if symmetry_batch_timeout != None and (type(symmetry_batch_timeout) != "int" or symmetry_batch_timeout < 1):
        fail("symmetry_batch_timeout must be a positive integer")
    if type(block) != "string":
        fail("block: %s's block is a %s, not the label of a block's target" % (name, type(block)))
    processes = _processes(name, {
        "parameters": parameters,
        "parameters_files": parameters_files,
        "requirements": requirements,
        "requirements_files": requirements_files,
    }, variant = True)
    _check_known(name, processes, True, known_postlayout_failures, known_asymmetries, known_mismatches, known_undeclared_instances)
    package = native.package_name()
    library, library_visibility = _library(name, package, visibility, known_postlayout_failures)

    # Its parameters and requirements on each process, over its block's,
    # which its checks read and tests and binaries get from BUILD
    # (`built_parameters`).
    built = {"parameters": {}, "requirements": {}}
    for pdk in processes:
        source = "//%s:%s on %s" % (package, name, pdk)
        target = name + "_" + pdk + "_parameters"
        _block_parameters(
            name = target,
            block = block,
            pdk = pdk,
            file = parameters_files.get(pdk),
            values = json.encode(parameters.get(pdk, {})),
            source = source,
        )
        built["parameters"][pdk] = ":" + target
        target = name + "_" + pdk + "_requirements"
        _variant_requirements(
            name = target,
            block = block,
            pdk = pdk,
            file = requirements_files.get(pdk),
            values = json.encode(requirements[pdk]) if pdk in requirements else "",
            source = source,
        )
        built["requirements"][pdk] = ":" + target
    schedule = simulations or struct(stages = 0, planning_batches = 0, timeout = 0)

    # The variant: its block's code, and what its checks are built from.
    _block(
        name = library,
        deps = [block],
        block = "//%s:%s" % (package, name),
        processes = processes,
        parameters_files = built["parameters"],
        requirements_files = built["requirements"],
        known_mismatches = {pdk: json.encode(groups) for pdk, groups in known_mismatches.items()},
        stages = schedule.stages,
        planning_batches = schedule.planning_batches,
        timeout = schedule.timeout,
        symmetry_timeout = symmetry_batch_timeout or 0,
        visibility = library_visibility,
    )

    # Every check of a block with a layout, as a block's are made.
    _block_checks(
        name = name,
        block = ":" + library,
        processes = processes,
        layout = True,
        golden = layout_golden or name + "_layout_golden.textproto",
        size = size,
        shard_count = shard_count,
        known_postlayout_failures = known_postlayout_failures,
        known_asymmetries = known_asymmetries,
        known_undeclared_instances = known_undeclared_instances,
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

def _merged_parameters(name, package, generator, processes, parameters_files, parameters, code, children):
    """The parameter files that the block's targets use, by PDK.

    Each is `name_<pdk>_parameters`: for a parent, a file built from its
    file of `parameters_files` and its values of `parameters`, if it has
    them, with its children's filled in (`_block_parameters`); else, where
    the block states `parameters` on the PDK, a file built from them,
    merged over its file of `parameters_files` if it has one; both
    `name_<pdk>_parameters.textproto` (see `parameters` and `children` in
    `ledare_block`). Elsewhere, an alias of its file.
    """

    # The tool imports the generator from the block's code, `code` (see
    # `name_code`), and a parent's children's from it too. Every block has
    # it, also one that states no `parameters`, as its LedareBlockInfo
    # names it for what merges values over the block's.
    tool = name + "_merged_parameters"
    py_binary(
        name = tool,
        main_module = "ic.ledare.merged_parameters",
        deps = [code, "//ic/ledare:merged_parameters"],
        visibility = ["//visibility:private"],
    )
    generator_module, _, generator_function = generator.partition(":")
    built = {}
    for pdk in processes:
        target = name + "_" + pdk + "_parameters"
        if native.existing_rule(target):
            fail("%s: the package already has a rule %s, which is the name of the block's parameters on %s" % (name, target, pdk))
        file = parameters_files.get(pdk)
        if children:
            _block_parameters(
                name = target,
                merger = ":" + tool,
                generator = _module(package, generator_module) + ":" + generator_function,
                source = "//%s:%s on %s" % (package, name, pdk),
                file = file,
                values = json.encode(parameters.get(pdk, {})),
                children = children,
                pdk = pdk,
            )
            built[pdk] = ":" + target
            continue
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
    return ["--known=" + _quoted(entry) for entry in _known_entries(known_mismatches)]

def _known_entries(known_mismatches):
    """The entries of one PDK's `known_mismatches`, `<group>|<rule>|<why>`.

    Sorted by group, then rule, as both tests get them.
    """
    return [
        "|".join([group, rule, why])
        for group, rules in sorted(known_mismatches.items())
        for rule, why in sorted(rules.items())
    ]

def _known_arguments(info, pdk, test):
    """The `--known` arguments of `test`, from the block's LedareBlockInfo.

    `test` is "symmetry" or "matching", each of which reads its own rules of
    the block's `known_mismatches` on `pdk` (`_read_by`). They are for a file
    of arguments, which needs no quoting; a reason with a line break fails
    the build there (`_arguments_file`).
    """
    return ["--known=" + entry for entry in _known_entries(_read_by(test, info.known_mismatches.get(pdk, {})))]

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

def _symmetry_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    simulations = ctx.attr.simulations[SimulationsInfo]
    files = [
        extracted_netlist(ctx.label, layout, ctx.attr.extraction[LedareExtractionInfo]),
        layout.circuit,
        info.parameters_files[pdk],
    ] + ([info.requirements_files[pdk]] if info.spec else [])

    # A block without a spec, which is work in progress, names no operating
    # point and has no requirements.
    out = _arguments_file(ctx, [
        "symmetry",
        "--extracted=" + _rlocationpath(ctx, files[0]),
        "--circuit=" + _rlocationpath(ctx, files[1]),
        "--pdk=" + pdk,
        "--generator=" + info.generator,
    ] + (["--spec=" + info.spec] if info.spec else []) + [
        "--parameters-file=" + _rlocationpath(ctx, files[2]),
    ] + (["--requirements-file=" + _rlocationpath(ctx, files[3])] if info.spec else []) + [
        "--simulation-manifest=" + _rlocationpath(ctx, simulations.manifest),
    ] + [
        "--simulation-results=" + _rlocationpath(ctx, result)
        for result in simulations.results
    ] + _known_arguments(info, pdk, "symmetry"))
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files + [simulations.manifest] + simulations.results),
    )]

# The symmetry test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see ic/ledare/layout/check.py):
# the netlist extracted from the layout, from its extraction's
# LedareExtractionInfo, which must be of the layout, and the layout's
# circuit and process, from its LedareLayoutInfo; the block's
# generator, spec, parameters and
# requirements on the process, and the parasitic rules of its
# `known_mismatches` there, from its LedareBlockInfo; and the calibration's
# simulations, from the pool. With those files in its runfiles.
_symmetry_arguments = rule(
    implementation = _symmetry_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The layout's `name_<pdk>_extraction`.
        "extraction": attr.label(mandatory = True, providers = [LedareExtractionInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
    },
)

def _matching_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    check_layout(info)
    parameters_file = info.parameters_files[pdk]
    tested = [
        (layout, file)
        for layout, process, file in ctx.attr.block[_DependedOnInfo].blocks.to_list()
        if process == pdk
    ]
    out = _arguments_file(ctx, [
        "--layout=" + info.layout,
        "--parameters-file=" + _rlocationpath(ctx, parameters_file),
        "--pdk=" + pdk,
    ] + [
        "--tested=%s|%s" % (layout, _rlocationpath(ctx, file))
        for layout, file in tested
    ] + _known_arguments(info, pdk, "matching"))
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, parameters_file] + [file for _, file in tested]),
    )]

# The matching test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see ic/ledare/layout/matching.py):
# the block's layout generator and parameters on the process, and the
# rules of its `known_mismatches` there that the test reads, from its
# LedareBlockInfo; and, as `--tested`, the layout and parameter file on the
# process of every block that the block depends on, its own after theirs,
# which their own tests draw, as the `_depended_on` aspect gathers them.
# With the parameter files in its runfiles.
_matching_arguments = rule(
    implementation = _matching_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo], aspects = [_depended_on]),
        "pdk": attr.string(mandatory = True),
    },
)

def _layout_checks(name, block, pdk, known_asymmetry):
    """The symmetry and matching tests of a block's layout on `pdk`.

    Rules build the symmetry test's simulations and both tests' arguments
    from the block's LedareBlockInfo and the layout's LedareLayoutInfo, at
    analysis time; what is chosen when BUILD files load is stated here: the
    targets' names, the tests' sizes and dependencies (the PDK that each
    test imports), and whether the layout is known to fail the symmetry
    test. See `ledare_block` for each test.

    Args:
      name: The targets' prefix, `<block>_<pdk>`, as `_layout_targets`'s,
        which makes the layout and its extraction.
      block: The block's `name` (`name_library` for a known post-layout
        failure), which returns its LedareBlockInfo.
      pdk: The process, one of the block's.
      known_asymmetry: Whether the layout is known to fail the symmetry
        test on `pdk` (`known_asymmetries`), which tags it "manual".
    """

    # Private to the package, as the layout's targets are (`_layout_targets`).
    private = ["//visibility:private"]
    layout = ":" + name + "_layout"
    extraction = ":" + name + "_extraction"
    deps = [block, "//ic/ledare/layout:check", "//ic/ledare/pdk:" + pdk]

    # The mirror images of nets must have the same parasitics, and the
    # members of matched groups what their levels ask for; see
    # ic/ledare/layout/mirror.py. The planner is the test's own program, as
    # a spec check's is, which depends on the block's `name` and which the
    # pool takes as its runner.
    symmetry = name + "_symmetry"
    planner = symmetry + "_plan_tool"
    py_binary(
        name = planner,
        testonly = True,
        main_module = "ic.ledare.layout.check",
        deps = deps,
        tags = ["manual"],
        visibility = private,
    )
    pool = symmetry + "_simulations"
    symmetry_simulations(
        name = pool,
        testonly = True,
        block = block,
        layout = layout,
        extraction = extraction,
        runner = ":" + planner,
        models = "//ic/ledare/pdk:" + pdk + "_simulation",
        model_root = "//ic/ledare/pdk:" + pdk + "_root",
        tags = ["manual"],
        visibility = private,
    )
    _symmetry_arguments(
        name = symmetry + "_arguments",
        testonly = True,
        block = block,
        layout = layout,
        extraction = extraction,
        simulations = ":" + pool,
        tags = ["manual"],
        visibility = private,
    )
    parallel_py_test(
        name = symmetry,
        # Simulations are declared dependencies; this one-CPU test
        # combines the complete calibration and checks the parasitics.
        size = "medium",
        main_module = "ic.ledare.layout.check",
        args = ["@$(rlocationpath :" + symmetry + "_arguments)"],
        data = [":" + symmetry + "_arguments"],
        deps = deps,
        tags = ["manual"] if known_asymmetry else [],
    )

    # How well the matched groups match, measured from the layout drawn
    # in process, as the golden test draws it; see
    # ic/ledare/layout/matching.py. The blocks that the block depends on,
    # each with the parameters that its own test draws it from, say which
    # placed cells' shortfalls are their own tests'.
    matching = name + "_matching"
    _matching_arguments(
        name = matching + "_arguments",
        testonly = True,
        block = block,
        pdk = pdk,
        tags = ["manual"],
        visibility = private,
    )
    py_test(
        name = matching,
        size = "small",
        main_module = "ic.ledare.layout.matching",
        args = ["@$(rlocationpath :" + matching + "_arguments)"],
        data = [":" + matching + "_arguments"],
        deps = [
            block,
            "//ic/ledare/layout:matching",
            "//ic/ledare/pdk:" + pdk + "_descriptor",
        ],
    )

def _golden_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo] if LedareBlockInfo in ctx.attr.block else None
    if bool(ctx.attr.processes) == bool(ctx.attr.parameters_files):
        fail("%s: a golden test takes `processes`, to draw the block's own parameters, or `parameters_files`, not %s" % (
            ctx.label,
            "both" if ctx.attr.processes else "neither",
        ))
    if ctx.attr.parameters_files:
        files = {pdk: _single_file(target) for pdk, target in ctx.attr.parameters_files.items()}
    elif not info:
        fail("%s: %s is no block's `name`, which would return LedareBlockInfo, so its golden test needs `parameters_files`" % (
            ctx.label,
            ctx.attr.block.label,
        ))
    elif sorted(ctx.attr.processes) != sorted(info.processes):
        fail("%s: %s has parameters on %s, not on %s" % (
            ctx.label,
            info.block,
            ", ".join(info.processes),
            ", ".join(ctx.attr.processes),
        ))
    else:
        files = {pdk: info.parameters_files[pdk] for pdk in ctx.attr.processes}
    if ctx.attr.layout:
        layout = ctx.attr.layout
    elif info:
        check_layout(info)
        layout = info.layout
    else:
        fail("%s: %s is no block's `name`, which would return LedareBlockInfo, so its golden test needs `layout`" % (
            ctx.label,
            ctx.attr.block.label,
        ))
    golden = [ctx.file.golden] if ctx.file.golden else []
    out = _arguments_file(ctx, [
        "--layout=" + layout,
        "--source=" + ctx.attr.source,
        "--target=" + ctx.attr.target,
    ] + [
        "--parameters-file=%s=%s" % (pdk, _rlocationpath(ctx, file))
        for pdk, file in files.items()
    ] + ["--changes=" + change for change in ctx.attr.changes] + [
        "--golden=" + _rlocationpath(ctx, file)
        for file in golden
    ])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files.values() + golden),
    )]

# A golden test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see
# ic/ledare/layout/block_golden.py): the layout generator and the
# parameters on each process, from `block`'s LedareBlockInfo unless given,
# and the golden file, the test's and the changes. With the files in its
# runfiles.
_golden_arguments = rule(
    implementation = _golden_arguments_impl,
    attrs = {
        # A block's `name` (`name_library` for a known post-layout
        # failure), or another library that holds the layout generator.
        "block": attr.label(mandatory = True),
        "changes": attr.string_list(),
        # The golden file, if it exists yet.
        "golden": attr.label(allow_single_file = True),
        # The layout generator, "module:function" with the module's dotted
        # path, or "" for the block's.
        "layout": attr.string(),
        # Dict from process to the parameter file, or none for the block's.
        "parameters_files": attr.string_keyed_label_dict(allow_files = True),
        # The processes to draw the block's parameters on, all of them, in
        # the order of the arguments, without `parameters_files`.
        "processes": attr.string_list(),
        # The golden file's path in the workspace, which --update writes.
        "source": attr.string(mandatory = True),
        # The test's label, which the golden file names.
        "target": attr.string(mandatory = True),
    },
)

def _in_package(package, path):
    """`path`, a file's path in `package`, as a label; a label as it is."""
    if path.startswith(("//", "@", ":")):
        return path
    return "//" + package + ":" + path

def layout_golden_test(
        name,
        block,
        processes = None,
        layout = None,
        parameters_files = None,
        golden = None,
        changes = [],
        size = "small",
        shard_count = 1):
    """A golden test of what a layout generator draws.

    The test draws the layout from the parameters on each process, or,
    given `changes`, the variants that they make of the parameters'
    `ledare.MosfetSize` fields instead, and checks the drawings' hashes
    against the golden file and the fingers recognised in each layout
    against the schematic (ic/ledare/layout/block_golden.py). Its arguments
    come from a rule, `name_arguments`, which reads the layout generator and
    the parameters from the block's LedareBlockInfo, or takes them as given.
    `bazel run` it with `-- --update` to write the file; `bazel run
    //ic/ledare/layout:golden_update` finds it by its tag, `layout_golden`,
    and updates it with the others. `ledare_block` makes one for a block's
    own parameters, `name_layout_golden`; a block's package makes one for
    another layout that it keeps, and ic/framework_tests one of the size
    variants of a block's layout. See "Changing what layout code draws" in
    ic/ledare/docs/layout.md.

    Args:
      name: the test.
      block: the block's `name`, e.g. "//ic/blocks/ota" or ":ota", whose
        LedareBlockInfo gives the layout generator and the parameters on
        each process; or, with `layout` and `parameters_files`, a library
        that holds the layout generator. Its package holds the layout's
        file.
      processes: the block's processes, all of them, on which the test
        draws the block's parameters, in this order; the test depends on
        their PDKs' descriptors. Not with `parameters_files`: given both,
        or neither, the rule that writes the test's arguments fails.
      layout: another layout generator than the block's, as
        "module:function", where module is a file in the block's package
        without ".py".
      parameters_files: dict from PDK name to the parameter file, in place
        of the block's parameters: its path in the block's package, or a
        label, such as another target's built parameters
        (`//ic/blocks/double_tail:double_tail_authored_<pdk>_parameters`).
        Not with `processes`.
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
    labels = {pdk: _in_package(block_package, path) for pdk, path in (parameters_files or {}).items()}
    layout_module, _, layout_function = (layout or "").partition(":")
    golden_file = golden or name + ".textproto"
    found = native.glob([golden_file], allow_empty = True)
    arguments = name + "_arguments"
    _golden_arguments(
        name = arguments,
        testonly = True,
        block = block,
        processes = processes or [],
        layout = _module(block_package, layout_module) + ":" + layout_function if layout else "",
        parameters_files = labels,
        golden = found[0] if found else None,
        source = package + "/" + golden_file,
        target = "//" + package + ":" + name,
        changes = changes,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )
    py_test(
        name = name,
        size = size,
        shard_count = shard_count,
        main_module = "ic.ledare.layout.block_golden",
        args = ["@$(rlocationpath :" + arguments + ")"],
        data = [":" + arguments],
        deps = [
            block,
            "//ic/ledare/layout:block_golden",
        ] + ["//ic/ledare/pdk:" + pdk + "_descriptor" for pdk in (processes or labels)],
        tags = ["layout_golden"],
    )

def _sweep_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    files = info.parameters_files.values() + info.requirements_files.values()
    args = [
        "--block=" + info.block,
        "--generator=" + info.generator,
        "--spec=" + info.spec,
    ] + [
        "--parameters-file=%s=%s" % (pdk, _rlocationpath(ctx, file))
        for pdk, file in info.parameters_files.items()
    ] + [
        "--requirements-file=%s=%s" % (pdk, _rlocationpath(ctx, file))
        for pdk, file in info.requirements_files.items()
    ]
    tools = [ctx.attr.magic, ctx.attr.netgen, ctx.attr.klayout]
    if any(tools):
        # The macro gives them to a block that it knows has a layout.
        check_layout(info)
        if not all(tools):
            fail("%s: a sweep that checks a layout needs Magic, netgen and KLayout" % ctx.label)
    elif info.layout:
        fail("%s: %s has a layout generator, but its sweep isn't given the tools that check a layout" % (ctx.label, info.block))
    tools = [tool[DefaultInfo] for tool in tools if tool]
    if info.layout:
        executables = [tool.files_to_run.executable for tool in tools]
        args += ["--layout=" + info.layout] + [
            "--%s=%s" % (flag, _rlocationpath(ctx, executable))
            for flag, executable in zip(("magic", "netgen", "klayout"), executables)
        ]
        files += executables
    out = _arguments_file(ctx, args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files).merge_all([tool.default_runfiles for tool in tools]),
    )]

# The sweep's arguments, a file of them, one a line, which it reads (`@` and
# its path in the runfiles; see ic/ledare/sweep/sweep.py): the block's label,
# generator, spec and layout generator, and its parameters and requirements
# on each process, from its LedareBlockInfo, and with a layout, the tools
# that check it. With them in its runfiles. The macro gives the tools only
# to a block with a layout, which it knows when BUILD files load, so that a
# sweep without a layout doesn't depend on them.
_sweep_arguments = rule(
    implementation = _sweep_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "klayout": attr.label(executable = True, cfg = "target"),
        "magic": attr.label(executable = True, cfg = "target"),
        "netgen": attr.label(executable = True, cfg = "target"),
    },
)

# The tools that a sweep of a block with a layout runs.
_SWEEP_TOOLS = {
    "klayout": "//tools/klayout:strmrun",
    "magic": "//tools/magic",
    "netgen": "@eda//:netgen",
}

def _children_arguments_impl(ctx):
    pdk = ctx.attr.pdk
    target = ctx.attr.block
    info = target[LedareBlockInfo]
    check_process(info, pdk)
    files = [info.parameters_files[pdk]]
    args = [
        "--block=" + info.block,
        "--generator=" + info.generator,
        "--pdk=" + pdk,
        "--parameters-file=" + _rlocationpath(ctx, files[0]),
    ]

    # A block without a spec, which is work in progress, has no benches.
    if info.spec:
        files.append(info.requirements_files[pdk])
        args += [
            "--spec=" + info.spec,
            "--requirements-file=" + _rlocationpath(ctx, files[1]),
        ]
    passed = _child_arguments(info.children, pdk, lambda file: _rlocationpath(ctx, file))

    # Whose code the other blocks that the block depends on are, and its
    # own, which they place: the block's isn't another's, nor is that of
    # any target whose code is the same block's, its owner's, as a
    # variant's block's is the variant's.
    others = [
        "--other=%s|%s|%s" % (block, generator, ",".join(modules))
        for block, owner, generator, modules in target[_DependedOnInfo].codes.to_list()
        if owner != info.owner
    ]
    out = _arguments_file(ctx, args + passed.args + others)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files + passed.files),
    )]

# The children test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see ic/ledare/children.py): the
# block's label, generator and parameters on the process, its spec and
# requirements there, if it has a spec, and its children, from its
# LedareBlockInfo; and the label, declared generator and source modules of
# each other block that it depends on, which the `_depended_on` aspect
# gathers. With the files in its runfiles.
_children_arguments = rule(
    implementation = _children_arguments_impl,
    attrs = {
        # The block's `name` (`name_library` for a known post-layout
        # failure, or for a block that is work in progress).
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo], aspects = [_depended_on]),
        "pdk": attr.string(mandatory = True),
    },
)

def _children_test(name, block, pdk, tags):
    """The children test of a block on `pdk`, `name`, and its arguments.

    A rule writes the test's arguments from the LedareBlockInfo of the
    block and of the blocks that it depends on. The test depends on the
    block, whose code imports the children's and theirs, and on the PDK's
    descriptor, from which it builds the schematic and the benches, which
    it doesn't simulate.

    Args:
      name: The test, `<block>_<pdk>_children`.
      block: The block's `name` (`name_library` for a known post-layout
        failure, or for a block that is work in progress).
      pdk: The process, one of the block's and every child's.
      tags: The test's tags; its arguments' target is also "manual".
    """
    arguments = name + "_arguments"
    _children_arguments(
        name = arguments,
        testonly = True,
        block = block,
        pdk = pdk,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )
    py_test(
        name = name,
        size = "small",
        main_module = "ic.ledare.children",
        args = ["@$(rlocationpath :" + arguments + ")"],
        data = [":" + arguments],
        deps = [
            block,
            "//ic/ledare:children",
            "//ic/ledare/pdk:" + pdk + "_descriptor",
        ],
        tags = tags,
    )

def _block_checks(
        name,
        block,
        processes,
        layout,
        golden,
        size,
        shard_count,
        known_postlayout_failures,
        known_asymmetries,
        known_undeclared_instances,
        spec = True):
    """Every check of a block, and its sweep, made from its target `block`.

    Rules build each check's actions from the block's LedareBlockInfo, and
    the layout's checks from the layout's LedareLayoutInfo, at analysis
    time, so the block's target is all that they need of it, in any
    package. What is chosen when BUILD files load is given here: the
    targets' names, the block's processes and whether it has a layout,
    which decide which targets exist, the tests' sizes, and the known
    failures, which tag tests "manual". See `ledare_block` for each target.

    Args:
      name: The targets' prefix, the block's name.
      block: The block's `name` (`name_library` for a known post-layout
        failure), which returns its LedareBlockInfo.
      processes: The block's processes.
      layout: Whether the block has a layout generator, which decides
        whether the layout's targets, and those of the spec after it,
        exist. A block's BUILD file states it; a variant in another
        package can't read it there, so a variant's block must have one,
        and the rules that read a layout generator fail, naming the
        block, if it has none (`check_layout`).
      golden: The golden file's path in the package.
      size: The spec checks' size.
      shard_count: The spec checks' shards.
      known_postlayout_failures: Dict from PDK name to why the block is
        known to fail its spec post-layout there.
      known_asymmetries: Dict from PDK name to why the block's layout is
        known to fail the symmetry test there.
      known_undeclared_instances: Dict from PDK name to why the block is
        known to place other blocks' modules at parameters that none of its
        children has there, which tags its children test "manual".
      spec: Whether the block has a spec, without which it has no spec
        checks and no sweep (a block that is work in progress).
    """
    for pdk in processes:
        # The block places other blocks' modules only at its children's
        # parameters, which it names in its LedareBlockInfo; see
        # ic/ledare/children.py.
        _children_test(
            name = name + "_" + pdk + "_children",
            block = block,
            pdk = pdk,
            tags = ["manual"] if pdk in known_undeclared_instances else [],
        )
        if spec:
            _spec_check(
                name = name + "_" + pdk,
                block = block,
                pdk = pdk,
                size = size,
                shard_count = shard_count,
                tags = [],
            )
        if not layout:
            continue
        _layout_targets(
            name = name + "_" + pdk,
            block = block,
            pdk = pdk,
            known_failure = known_postlayout_failures.get(pdk),
        )
        _layout_checks(
            name = name + "_" + pdk,
            block = block,
            pdk = pdk,
            known_asymmetry = pdk in known_asymmetries,
        )
        if spec:
            _spec_check(
                name = name + "_" + pdk + "_postlayout",
                block = block,
                pdk = pdk,
                size = size,
                shard_count = shard_count,
                tags = ["manual"] if pdk in known_postlayout_failures else [],
                extracted = name + "_" + pdk + "_extracted.spice",
                lvs = name + "_" + pdk + "_lvs_report.binarypb",
            )

    # Golden hashes of what the layout generator draws from the parameters
    # on every PDK; see "Changing what layout code draws" in
    # ic/ledare/docs/layout.md.
    if layout:
        layout_golden_test(
            name = name + "_layout_golden",
            block = block,
            processes = processes,
            golden = golden,
        )

    # Checks variants of the parameters against the spec, which a block
    # that is work in progress may lack; see ic/ledare/docs/sweeps.md. It
    # depends on the library, also if the block is known to fail
    # post-layout: a sweep is how to explore fixes.
    if not spec:
        return
    _sweep_arguments(
        name = name + "_sweep_arguments",
        block = block,
        tags = ["manual"],
        visibility = ["//visibility:private"],
        **(_SWEEP_TOOLS if layout else {})
    )
    py_binary(
        name = name + "_sweep",
        main_module = "ic.ledare.sweep.sweep",
        args = ["@$(rlocationpath :" + name + "_sweep_arguments)"],
        data = [":" + name + "_sweep_arguments"],
        deps = [
            block,
            "//ic/ledare/sweep",
        ] + ["//ic/ledare/pdk:" + pdk for pdk in processes],
    )

# The rules that write the arguments of a golden test and a sweep, and
# that build a parent's or a variant's parameters and a variant's
# requirements, for Ledare's own analysis tests
# (ic/ledare/known_failure_test, ic/ledare/scheduling_test,
# ic/ledare/variant_test), which make them on their own to test how they
# fail, or a variant's parameters from its block's target alone: made by
# the macros, a failing one would break every test that reads it. Blocks
# use the macros.
rules_for_tests = struct(
    block_parameters = _block_parameters,
    variant_requirements = _variant_requirements,
    golden_arguments = _golden_arguments,
    sweep_arguments = _sweep_arguments,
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
