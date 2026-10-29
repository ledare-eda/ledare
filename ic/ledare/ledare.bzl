"""Bazel macros for Ledare blocks."""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("@rules_python//python:py_cc_link_params_info.bzl", "PyCcLinkParamsInfo")
load("@rules_python//python:py_info.bzl", "PyInfo")
load("@rules_python//python:py_library.bzl", "py_library")
load("@rules_python//python:py_test.bzl", "py_test")
load("//ic/ledare/layout:layout.bzl", "LedareDrcInfo", "LedareExtractionInfo", "LedareLayoutInfo", "LedareLvsInfo", "block_layout", "extracted_netlist", "layout_drc", "layout_extraction", "layout_gds", "layout_lvs", "layout_process")
load("//ic/ledare/pdk:pdks.bzl", "PDKS")
load("//ic/ledare/spec:report.bzl", "spec_report")
load("//ic/ledare/spec:simulation.bzl", "SimulationsInfo", "electromigration_simulations", "spec_simulations", "symmetry_simulations", _simulation_schedule = "simulation_schedule")
load(":block_info.bzl", "LedareBlockInfo", "check_layout", "check_process")
load(":single_cpu.bzl", "single_cpu_action")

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
      a dict from each process to the File of its built parameters there;
      its use, `spec`, `requirements_files`, `layout` and
      `no_electromigration_check`, which the parent's children test reads;
      and its `known_overcurrents`, which the parent's electromigration
      test reads; as its own LedareBlockInfo has them.
    """
    children = {}
    for field, target in targets.items():
        info = target[LedareBlockInfo]
        children[field] = struct(
            block = info.block,
            generator = info.generator,
            known_overcurrents = info.known_overcurrents,
            layout = info.layout,
            no_electromigration_check = info.no_electromigration_check,
            parameters_files = info.parameters_files,
            processes = info.processes,
            requirements_files = info.requirements_files,
            spec = info.spec,
        )
    return children

def _child_arguments(children, pdk, path, prefix = "", uses = False):
    """The `--child` arguments of `children` on `pdk`, and their files.

    Each is `--child=<field>|<label>|<generator>|<path>`, which
    ic/ledare/child.py reads, after `prefix`; with `uses`, each followed by
    `--child-use=<field>|<spec>|<requirements path>`, the child's use,
    which the children test reads (`cooler`), the path empty for a child
    that has no electromigration check, which states no lifetime: whose
    target lists no_electromigration_check, or that has no layout. It
    fails if a child has no parameters on `pdk`, naming the processes that
    it has.

    Args:
      children: Dict from a field to its child, as `_children_of` gives it.
      pdk: The process.
      path: The function that gives a File's path as the tool finds it.
      prefix: What each argument's value starts with: a sweep's, which
        has every process's children, `<pdk>=`.
      uses: Whether to give each child's use too, its spec and its
        requirements on `pdk`, only for the children test, so that a
        child's requirements reach no other tool's inputs.

    Returns:
      A struct of `args`, a list of arguments, and `files`, the children's
      parameter files on `pdk`, and with `uses` their requirement files.
    """
    args = []
    files = []
    for field, child in children.items():
        check_process(child, pdk)
        file = child.parameters_files[pdk]
        args.append("--child=%s%s|%s|%s|%s" % (prefix, field, child.block, child.generator, path(file)))
        files.append(file)
        if uses:
            # A child has a spec, as a block without one can't be used.
            unchecked = child.no_electromigration_check or not child.layout
            requirements = "" if unchecked else path(child.requirements_files[pdk])
            if requirements:
                files.append(child.requirements_files[pdk])
            args.append("--child-use=%s%s|%s|%s" % (prefix, field, child.spec, requirements))
    return struct(args = args, files = files)

def _path(file):
    """`file`'s path in the execution root, as an action's argument."""
    return file.path

def _variant_block(ctx, pdk):
    """The LedareBlockInfo of a variant's block, `ctx.attr.block`, checked.

    A variant's targets are a complete block's, with a spec, on the block's
    processes, so its block must have one and `pdk` must be one of its
    processes. A block without a spec, which nothing can judge, is refused
    also where a variant reaches it as `name_library` rather than `name`,
    which fails to build. And they are a block's with a layout, or
    without one, as the variant states (`has_layout`, the rules'
    `layoutless`), which must be whether its block has one. Each rule that
    builds a variant's files from its block calls this first, and every
    target of the variant reads those files.

    Args:
      ctx: The rule's context, whose `block` is the variant's block, and
        `layoutless` whether the variant states that it has no layout;
        with `sizes`, the parameters of a layout that the block keeps,
        which have no targets of a block's, so `layoutless` isn't checked.
      pdk: The process.

    Returns:
      The block's LedareBlockInfo.
    """
    info = ctx.attr.block[LedareBlockInfo]
    if not info.spec:
        fail("%s has no spec, which nothing could judge a variant of it by, so it has no variants" % info.block)
    if pdk not in info.processes:
        fail("%s: a variant's processes are its block's, and %s has no parameters on %s, only on %s" % (ctx.label, info.block, pdk, ", ".join(info.processes)))

    # Whether its block has a layout decides which targets a variant has,
    # which its macro chose when BUILD files loaded and can't read of a
    # block in another package, so a variant states it; it must agree with
    # the block, so that no variant lacks the checks of its block's layout,
    # nor has checks of a layout that its block lacks.
    if not getattr(ctx.attr, "sizes", False) and ctx.attr.layoutless == bool(info.layout):
        if ctx.attr.layoutless:
            fail("%s: the variant states `has_layout = False`, but its block %s has a layout, which the variant's checks would leave out: remove `has_layout = False` from its ledare_variant" % (ctx.attr.source, info.block))
        fail("%s: the variant's block %s has no layout, so the variant has none to draw or check: state `has_layout = False` in its ledare_variant" % (ctx.attr.source, info.block))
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
        variant = [
            ("--sizes-of=" if ctx.attr.sizes else "--variant-of=") + info.block,
            "--base=" + base.path,
        ]

        # Outside the package of the block whose parameters message it is,
        # its owner, a variant sets only what that block exposes: a variant
        # of a variant, or of an alias, is compared with the owner, not with
        # the target that it names.
        owner = Label(info.owner)
        if (owner.repo_name, owner.package) != (ctx.label.repo_name, ctx.label.package):
            variant.append("--exposed-by=" + info.owner)
    else:
        # A child without a spec can't be judged, so nothing may use it,
        # also where its package names its `name_library`, which its `name`
        # refuses in its place.
        for field, target in ctx.attr.children.items():
            child = target[LedareBlockInfo]
            if not child.spec:
                fail("%s: its child in `%s`, %s, has no spec, so nothing can judge it, and no other block can use it until it has one" % (ctx.attr.source, field, child.block))

        # A parent with a layout places each child's cell, as the child's
        # own tests check it, so each child must have a layout.
        if not ctx.attr.layoutless:
            for field, target in ctx.attr.children.items():
                child = target[LedareBlockInfo]
                if not child.layout:
                    fail("%s: the parent has a layout, but its child in `%s`, %s, has none, so the parent's layout would place a cell that no test of the child's draws: give %s a layout, or leave out the parent's" % (ctx.attr.source, field, child.block, child.block))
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
# for a child known to fail post-layout or without a spec, also as its
# `name_library`, for a child without parameters on the process, and for a
# child without a layout, where the parent has one; a
# variant's, for a block without a spec, without parameters on the
# process, or whose layout the variant misstates (`_variant_block`). The merger fails if the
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
        # Whether the parent, or the variant, has no layout: a parent with
        # one must have children with layouts, and a variant's must be
        # whether its block has one (`has_layout`). Not checked with
        # `sizes`.
        "layoutless": attr.bool(),
        # With `children`, the binary that builds the file, which imports
        # the parent's code and its children's: its `name_merged_parameters`.
        "merger": attr.label(cfg = "exec", executable = True),
        "pdk": attr.string(mandatory = True),
        # With `block`, whether these are the block's parameters at other
        # sizes (`parameters_library`), which merge as a variant's do, but
        # whose header says that they are no variant.
        "sizes": attr.bool(),
        # What the file's header and errors name: the parent and the process.
        "source": attr.string(mandatory = True),
        # The parent's values on the process, as json.encode gives them.
        "values": attr.string(default = "{}"),
    },
)

def _forwarded(library):
    """The providers of a py_library, forwarded unchanged.

    What depends on the target that returns them imports the library as it
    would the library itself: rules_python reads PyInfo, the default
    runfiles and, for C extensions, PyCcLinkParamsInfo of a dependency;
    coverage reads InstrumentedFilesInfo; and the aspects' output groups,
    such as ty's, are forwarded. No default files.
    """
    providers = [
        DefaultInfo(
            files = depset(),
            default_runfiles = library[DefaultInfo].default_runfiles,
            data_runfiles = library[DefaultInfo].data_runfiles,
        ),
        library[PyInfo],
    ]
    for forwarded in (PyCcLinkParamsInfo, InstrumentedFilesInfo, OutputGroupInfo):
        if forwarded in library:
            providers.append(library[forwarded])
    return providers

def _block_impl(ctx):
    if len(ctx.attr.deps) != 1:
        fail("%s forwards one library, not %d" % (ctx.label, len(ctx.attr.deps)))
    code = ctx.attr.deps[0]

    # A variant's `deps` is its block's target, which it forwards as a
    # block forwards its code, and whose LedareBlockInfo gives what the
    # variant shares with the block: its code's entry points and binaries,
    # and its children. Its built files and loading-time facts are its own.
    base = code[LedareBlockInfo] if LedareBlockInfo in code else None

    # The block's code, forwarded unchanged (`_forwarded`). A rule that
    # reads LedareBlockInfo reads these from the same target. No default
    # files: `$(locations ...)` of a block names none of its sources, which
    # are private to its package.
    providers = _forwarded(code)

    if base:
        shared = base
    else:
        for attribute in ("generator", "parameters_merger", "stages"):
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

    # A variant takes its block's schedule unless it states its own.
    simulations = base.simulations if base and not ctx.attr.stages else simulation_schedule(
        stages = ctx.attr.stages,
        planning_batches = ctx.attr.planning_batches,
    )
    symmetry_simulations = simulation_schedule(stages = _SYMMETRY_STAGES, planning_batches = 1)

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
        known_overcurrents = {pdk: json.decode(nets) for pdk, nets in ctx.attr.known_overcurrents.items()},
        no_electromigration_check = ctx.attr.no_electromigration_check or None,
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

# A block's `name` (or `name_library`, for a known post-layout failure or a
# block without a spec): its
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
        # Dict from process to `known_overcurrents` there, as json.encode
        # gives it.
        "known_overcurrents": attr.string_dict(),
        "layout": attr.string(),
        "layout_generator": attr.label(cfg = "exec", executable = True),
        # Why the electromigration test checks nothing, or "" (a block's or
        # a variant's own, never its block's).
        "no_electromigration_check": attr.string(),
        "parameters_files": attr.string_keyed_label_dict(allow_files = [".textproto"], mandatory = True),
        "parameters_merger": attr.label(cfg = "exec", executable = True),
        "planning_batches": attr.int(),
        "processes": attr.string_list(mandatory = True),
        # Without a spec, none: a block may lack one, and then has no
        # requirements.
        "requirements_checker": attr.label(cfg = "exec", executable = True),
        "requirements_files": attr.string_keyed_label_dict(allow_files = [".textproto"]),
        "spec": attr.string(),
        # The schedule, which a variant that states none takes from its
        # block: 0 for none.
        "stages": attr.int(),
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
        # Whether the variant states that it has no layout
        # (`has_layout = False`), which must be whether its block has none.
        "layoutless": attr.bool(),
        "pdk": attr.string(mandatory = True),
        # What the file's header and errors name: the variant and the
        # process.
        "source": attr.string(mandatory = True),
        # The variant's values on the process, as json.encode gives them,
        # or "" for none.
        "values": attr.string(),
    },
)

_ParametersInfo = provider(
    doc = """A parameters library's built files, which the rules that write
the arguments of a golden, explain or matching test read in place of a
block's (`layout_golden_test`, `picture_explain`, `layout_matching_test`).""",
    fields = {
        "files": "Dict from process to the File of the parameters there.",
        "processes": "The processes, in the order of `files`.",
        "source": "What the files are of, e.g. \"//ic/blocks/ota:ota\".",
    },
)

def _parameters_text(source, library, generator, spec, parameters, requirements):
    """The module of a parameters library, `library`, of `source`.

    It makes a `Library` of the generator and the spec, or a `Parameters` of
    the generator alone, without `spec`, from the files' paths in the
    runfiles, and names its members (ic/ledare/parameters_library.py).
    """
    generator_module, _, generator_function = generator.partition(":")
    spec_module, _, spec_class = spec.partition(":")
    imports = ["from %s import %s as _generator" % (generator_module, generator_function)]
    arguments = ["_generator"]
    if spec:
        imports.append("from %s import %s as _Spec" % (spec_module, spec_class))
        arguments.append("_Spec")
    arguments.append(json.encode(source))
    names = ["PROCESSES = _LIBRARY.processes", "parameters = _LIBRARY.parameters", "parameters_file = _LIBRARY.parameters_file"]
    files = [("parameters", parameters)]
    if spec:
        files.append(("requirements", requirements))
        names += ["requirements = _LIBRARY.requirements", "requirements_file = _LIBRARY.requirements_file"]
    for kind, rlocations in files:
        arguments.append("%s={\n%s    }" % (kind, "".join([
            "        %s: %s,\n" % (json.encode(pdk), json.encode(rlocation))
            for pdk, rlocation in rlocations.items()
        ])))
    return "\n".join([
        '"""The built %s of a block, on each of its processes.' % ("parameters and requirements" if spec else "parameters"),
        "",
        "Of " + source + ", as its targets use them. ic/ledare/ledare.bzl",
        "writes this module for its parameters library,",
        library + ", whose runfiles have the files",
        "(see ic/ledare/parameters_library.py).",
        '"""',
        "",
    ] + imports + [
        "from ic.ledare import parameters_library",
        "",
        "_LIBRARY = parameters_library.%s(" % ("Library" if spec else "Parameters"),
    ] + ["    %s," % argument for argument in arguments] + [
        ")",
        "",
    ] + names) + "\n"

def _parameters_module_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    if ctx.attr.parameters_files:
        # Parameters that aren't the block's own (`parameters_library`),
        # without its requirements.
        parameters = {pdk: _single_file(target) for pdk, target in ctx.attr.parameters_files.items()}
        requirements = {}
        spec = ""
    else:
        parameters = info.parameters_files
        requirements = info.requirements_files
        spec = info.spec or ""
    out = ctx.actions.declare_file(ctx.attr.module + ".py")
    ctx.actions.write(out, _parameters_text(
        ctx.attr.source,
        "//%s:%s" % (ctx.label.package, ctx.attr.module),
        info.generator,
        spec,
        {pdk: _rlocationpath(ctx, file) for pdk, file in parameters.items()},
        {pdk: _rlocationpath(ctx, file) for pdk, file in requirements.items()},
    ))
    return [
        DefaultInfo(
            files = depset([out]),
            runfiles = ctx.runfiles(files = list(parameters.values()) + list(requirements.values())),
        ),
        _ParametersInfo(files = parameters, processes = list(parameters), source = ctx.attr.source),
    ]

# The module of a parameters library, `<module>.py`, written from the
# LedareBlockInfo of a block or a variant: it imports the block's generator
# and spec, by which ty types what it reads, the block's built parameters
# and requirements on each process (ic/ledare/parameters_library.py). With
# the files in its runfiles, for the library's `data`, and in
# _ParametersInfo.
_parameters_module = rule(
    implementation = _parameters_module_impl,
    attrs = {
        # The block's `name` (`name_library` for one that isn't finished),
        # or a variant's.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The module's name, the library's.
        "module": attr.string(mandatory = True),
        # Dict from process to parameter files in place of the block's,
        # whose module then has no requirements (`parameters_library`).
        "parameters_files": attr.string_keyed_label_dict(allow_files = [".textproto"]),
        # What the module's docstring and errors name the files of.
        "source": attr.string(mandatory = True),
    },
)

def _parameters_library_impl(ctx):
    return _forwarded(ctx.attr.deps[0]) + [ctx.attr.module[_ParametersInfo]]

# A parameters library, `name`: its module's py_library, which it forwards,
# so that what depends on it imports the module, and the module's
# _ParametersInfo, so that a golden, explain or matching test can take the
# library's label.
_parameters_library_rule = rule(
    implementation = _parameters_library_impl,
    attrs = {
        # The module's py_library, a list of one, under the name that ty's
        # aspect follows.
        "deps": attr.label_list(mandatory = True, providers = [PyInfo]),
        "module": attr.label(mandatory = True, providers = [_ParametersInfo]),
    },
)

def _parameters_library(name, block, source, visibility, parameters_files = {}):
    """A parameters library, `name`, of `block`'s parameters.

    It is testonly, as no block's code may read files: block code can't
    depend on it (and the purity test refuses its import).

    Args:
      name: The library, `<block>_parameters` for a block's or a variant's.
      block: The block's `name`, or `name_library`, whose code the library
        depends on, so that its module imports the generator and the spec.
      source: What its module names the files of: the block's label.
      visibility: The library's: the block's, so that a block that isn't
        finished keeps its library to its package and scratch code.
      parameters_files: Parameter files in place of the block's, by process.
    """
    _parameters_module(
        name = name + "_module",
        testonly = True,
        block = block,
        module = name,
        parameters_files = parameters_files,
        source = source,
        visibility = ["//visibility:private"],
    )
    py_library(
        name = name + "_code",
        testonly = True,
        srcs = [":" + name + "_module"],
        data = [":" + name + "_module"],
        deps = [
            block,
            "//ic/ledare:parameters_library",
        ],
        visibility = ["//visibility:private"],
    )
    _parameters_library_rule(
        name = name,
        testonly = True,
        deps = [":" + name + "_code"],
        module = ":" + name + "_module",
        visibility = visibility,
    )

def parameters_library(name, block, parameters, visibility = None):
    """A block's parameters at other sizes, and their library, for its tests.

    For the parameters of a layout that a block keeps beside its own, at the
    sizes that it is drawn at: the double tail's authored construction
    (`//ic/blocks/double_tail:double_tail_authored_parameters`). A use of a
    block at other sizes is a variant (`ledare_variant`), whose whole suite
    runs at them; these run only the tests that read them.

    Creates `name_<pdk>_parameters`, on each process of `parameters`, the
    block's built parameters there with its values merged over them, as a
    variant's are (outside the package of the block whose parameters
    message it is, only the fields that the block exposes), and
    `name_parameters`, their library, typed by the block's parameters
    message, without requirements (see `ledare_block`).

    Args:
      name: What the parameters are of, e.g. "double_tail_authored".
      block: The block's `name`, a block with a spec.
      parameters: Dict from process, one of the block's, to a dict of
        values that merge over its parameters there, as `ledare_variant`'s
        `parameters`; `{}` keeps the block's.
      visibility: The library's.
    """
    if not parameters:
        fail("parameters: %s states no processes, so it would be %s's own parameters, whose library is its `name_parameters`" % (name, block))
    package = native.package_name()
    files = {}
    for pdk, values in parameters.items():
        target = name + "_" + pdk + "_parameters"
        _block_parameters(
            name = target,
            block = block,
            pdk = pdk,
            values = json.encode(values),
            source = "//%s:%s on %s" % (package, name, pdk),
            sizes = True,
        )
        files[pdk] = ":" + target
    _parameters_library(
        name = name + "_parameters",
        block = block,
        source = "//%s:%s" % (package, name),
        visibility = visibility,
        parameters_files = files,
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
    # What a block's own tests check its layout at: for the matching tests
    # of the blocks that place it, which leave to its own test what the cell
    # that that test checks falls short of by itself (see
    # ic/ledare/layout/matching.py). And whose code a block is, its declared
    # generator and the modules of its sources: for the children tests of
    # the blocks that depend on it, which fail for another block's module at
    # parameters that no child has (ic/ledare/children.py), and their
    # matching tests, which fail for a cell of another block's code that no
    # block's own test checks.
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

def _other_arguments(target):
    """The `--other` arguments of the children and matching tests and the sweep.

    Whose code each other block that the block `target` depends on is: its
    label, declared generator and the modules of its sources, as the
    `_depended_on` aspect gathers them (see ic/ledare/child.py). The block's
    own code isn't another's, nor is that of any target whose code is the
    same block's, its owner's, as a variant's block's is the variant's.
    """
    owner = target[LedareBlockInfo].owner
    return [
        "--other=%s|%s|%s" % (block, generator, ",".join(modules))
        for block, block_owner, generator, modules in target[_DependedOnInfo].codes.to_list()
        if block_owner != owner
    ]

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

def _spec_check(name, block, pdk, shard_count, tags, layout = None, extracted = None, lvs = None):
    """A check of `block` against its spec on `pdk`: its reports and its test.

    Its simulations and its reports come from the block's LedareBlockInfo at
    analysis time, and the cells that it measures from its layout's
    LedareLayoutInfo; what is chosen when BUILD files load, the shards and
    the tags, is given here. The reports are build actions, one a shard,
    which write a SpecReport whether or not the block meets its spec
    (ic/ledare/spec/report.bzl); the test only reads them
    (ic/ledare/spec/reading.py), so it is small whatever the check costs.

    Args:
      name: The test, `<name>_<pdk>` or `<name>_<pdk>_postlayout`.
      block: The block's `name` (`name_library` for a known post-layout
        failure, or for a block without a spec), which returns its
        LedareBlockInfo.
      pdk: The process, one of the block's.
      shard_count: The report's actions.
      tags: The test's tags; its other targets are also "manual".
      layout: The block's `name_<pdk>_layout`, for a block with a layout,
        whose cells the check and its planning read, before layout and
        after it.
      extracted: The extracted netlist, for a check after layout.
      lvs: The LVS report of the layout, with `extracted`.

    Returns:
      The label of its reports, `<name>_report`.
    """

    # The check's program, which plans the pool's simulations and writes
    # the reports, as a binary that imports the block's code and its PDK
    # and nothing else. It depends on the block's `name`, its target, not
    # its sources: it isn't in LedareBlockInfo (see block_info.bzl).
    planner = name + "_simulations_plan"
    py_binary(
        name = planner,
        testonly = True,
        main_module = "ic.ledare.spec.runner",
        deps = [block, "//ic/ledare/pdk:" + pdk, "//ic/ledare/spec:runner"],
        tags = tags + ["manual"],
    )
    pool = name + "_simulations"
    spec_simulations(
        name = pool,
        testonly = True,
        block = block,
        pdk = pdk,
        runner = ":" + planner,
        layout = layout,
        extracted = extracted,
        lvs = lvs,
        models = "//ic/ledare/pdk:" + pdk + "_models",
        mismatch_models = "//ic/ledare/pdk:" + pdk + "_mismatch_models",
        tags = tags + ["manual"],
    )
    report = name + "_report"
    spec_report(
        name = report,
        testonly = True,
        block = block,
        pdk = pdk,
        runner = ":" + planner,
        simulations = ":" + pool,
        layout = layout,
        extracted = extracted,
        lvs = lvs,
        shards = shard_count,
        tags = tags + ["manual"],
    )
    py_test(
        name = name,
        size = "small",
        main_module = "ic.ledare.spec.reading",
        args = ["$(rlocationpaths :" + report + ")"],
        data = [":" + report],
        deps = ["//ic/ledare/spec:reading"],
        tags = tags,
    )
    return ":" + report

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

def _check_known(name, processes, layout, known_postlayout_failures, known_asymmetries, known_mismatches, known_overcurrents, no_electromigration_check):
    """Fails unless the known failures of a block or a variant hold reasons.

    Each is on one of its processes, where it has a layout, with a reason
    that isn't blank: a reason is what a known failure claims, and what
    `name_<pdk>_gds` and `name` fail to build with. Each of
    `known_overcurrents` also states the worst ratio to its limit that it
    accepts, a number above 1; and `no_electromigration_check`, of a block
    with a layout, is a reason, a string that isn't blank.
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
    for pdk, groups in known_mismatches.items():
        if not layout or pdk not in processes:
            fail("known_mismatches: %s has no layout on %s" % (name, pdk))
        for group, rules in groups.items():
            for rule, why in rules.items():
                if not why.strip():
                    fail("known_mismatches: %s on %s: %s falls short of %s, but why is empty" % (name, pdk, group, rule))
    for pdk, nets in known_overcurrents.items():
        if not layout or pdk not in processes:
            fail("known_overcurrents: %s has no layout on %s" % (name, pdk))
        for net, layers in nets.items():
            for layer, entry in layers.items():
                where = "known_overcurrents: %s on %s: %s's %s" % (name, pdk, net, layer)
                if type(entry) != "dict" or sorted(entry.keys()) != ["at_most", "why"]:
                    fail("%s is %r, not a dict of at_most, the worst ratio to its limit accepted, and why" % (where, entry))
                if type(entry["at_most"]) not in ("int", "float") or entry["at_most"] <= 1:
                    fail("%s: at_most is %r, not a number above 1, the worst ratio to its limit that it accepts" % (where, entry["at_most"]))
                if type(entry["why"]) != "string" or not entry["why"].strip():
                    fail("%s: why is empty" % where)
    if no_electromigration_check != None:
        if not layout:
            fail("no_electromigration_check: %s has no layout, which the electromigration test would check" % name)
        if type(no_electromigration_check) != "string" or not no_electromigration_check.strip():
            fail("no_electromigration_check: %s's is %r, not why its electromigration test checks nothing" % (name, no_electromigration_check))

def _library(name, package, visibility, known_postlayout_failures, spec = True):
    """The target that returns the LedareBlockInfo of a block or a variant.

    It is `name`, unless the block is known to fail post-layout, or has no
    spec (`spec`), so that nothing can judge it: it isn't finished, so no
    other block may build on it, which would hide what only its BUILD file
    records. `name` is then a target that fails to build, giving the
    reason, and this is `name_library`, which only its package and scratch
    code can use.

    Returns:
      The target's name and its visibility.
    """
    unfinished = []
    if known_postlayout_failures:
        unfinished.append("is known to fail its spec post-layout (%s), so no other block can use it until that is fixed; see known_postlayout_failures in its BUILD.bazel" % (
            "; ".join(["%s: %s" % (pdk, why) for pdk, why in sorted(known_postlayout_failures.items())])
        ))
    if not spec:
        unfinished.append("has no spec, so nothing can judge it, and no other block can use it until it has one; see spec in its BUILD.bazel")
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
        known_overcurrents = {},
        no_electromigration_check = None,
        children = {},
        deps = [],
        size = "small",
        shard_count = 1,
        simulations = None,
        visibility = None,
        layout_golden = None,
        qualification_table = None):
    """An IC block: its code, and tests that check it against its spec.

    Creates:

    * `name`: the block, for other blocks to use: a rule that forwards the
      block's code (`name_code`), so that what depends on it imports the
      code as from a py_library, and returns LedareBlockInfo (see
      block_info.bzl), what the block's checks are built from. If the block
      is known to fail its spec post-layout on any PDK, or has no spec, it
      is instead a target that fails to build, giving the reason, so that
      no other block can use it; the block is then
      `name_library`, which only the block's own package and scratch code
      (`//scratch/...`) can use.
    * `name_code`: the py_library of the block's code, private to the
      package, which `name` forwards, and which the binaries that its
      LedareBlockInfo names import (the layout generator, and the tools
      that build the block's parameters and requirements): `name` depends
      on them, so they can't depend on it.
    * `name_<pdk>`: for each of the block's PDKs, the keys of
      `parameters_files` and `parameters`, unless the block has no spec, a
      test that the block meets its spec on that PDK, with its
      requirements for that PDK (`name_<pdk>_requirements`). It reads the
      check's reports, `name_<pdk>_report`, build actions (one a shard,
      `name_<pdk>_report_<shard>.textproto`) that build the block for that
      PDK and check it against the spec, writing a SpecReport textproto
      whether or not it meets it; the test prints each failed
      measurement and error, and fails on any (ic/ledare/spec/reading.py).
      With a layout generator, the spec's tests can measure the layout it
      draws (`Spec.layout_size`), whose cells the reports and the planning
      of their simulations read from `name_<pdk>_layout`, so that a
      layout that can't be drawn fails them to build (decisions/specs.md,
      "Area, power and delay"). Rules build its simulations
      (`name_<pdk>_simulations`) and its reports from the LedareBlockInfo
      of `name`, or of `name_library` for a block known to fail
      post-layout, and the layout's LedareLayoutInfo.
    * `name_<pdk>_requirements`: for each PDK, the requirements that every
      target of the block reads, `name_<pdk>_requirements.textproto`, built
      from the PDK's file of `requirements_files` with its values of
      `requirements` merged over it, after checking them against the
      requirements message that the spec declares, or, for a block without
      either, from none, which only a spec of `NoRequirements` accepts (see
      ic/ledare/requirements.py).
    * `name_<pdk>_parameters`: for each PDK, the block's parameters, as
      its targets use them: the file of `parameters_files` with its values
      of `parameters` merged over it, and a parent's children's filled in,
      `name_<pdk>_parameters.textproto` (see ic/ledare/merged_parameters.py),
      or else an alias of the file.
    * `name_parameters`: the block's parameters library, for the tests and
      binaries that read its parameters and requirements. It is a module,
      `name_parameters.py`, which a rule writes from the LedareBlockInfo of
      `name` (`name_parameters_module`), with `name_<pdk>_parameters` and
      `name_<pdk>_requirements` in its runfiles, and which imports the
      block's generator and spec, by whose messages ty types its members
      (see ic/ledare/parameters_library.py): `PROCESSES`;
      `parameters(process)` and `requirements(process)`, each a message of
      its own, parsed from the built file on each call (the spec's
      requirements message, `NoRequirements` for a spec that declares
      none; a block without a spec has no `requirements`); and
      `parameters_file(process)` and `requirements_file(process)`, the
      files in the runfiles, for a tool that reads a file. Its label also
      gives `layout_golden_test`, `picture_explain` and
      `layout_matching_test` the files. It is testonly, as no block's code
      may read files (the purity test refuses its import too), and its
      visibility is `name`'s, or for a block that isn't finished,
      `name_library`'s.
    * `name_<pdk>_children`: for each PDK, a test that the block's
      schematic and the benches of its spec place other blocks' modules
      only at its children's parameters, so for a block that names no
      children, none (see ic/ledare/children.py). An undeclared instance
      has no known failure to list: declaring a variant is the fix. It
      simulates nothing: it builds each measurement's first stage at each
      condition, and the operating point at the nominal one, so a later
      stage, or an operating point at another condition, must not place a
      block that these don't. A rule writes its arguments
      (`name_<pdk>_children_arguments`) from the LedareBlockInfo of `name`,
      which names the children, and of the blocks that it depends on.
    * `name_purity`: a test that the block's code has no side effects.
    * `name_sweep`: a binary that checks variants of the block's parameters
      against its spec, through layout and post-layout simulation if the
      block has a layout, and reports the cells that a variant places that
      no target declares, which `name_<pdk>_children` would fail for. See
      ic/ledare/docs/sweeps.md. A rule writes its arguments
      (`name_sweep_arguments`) from the LedareBlockInfo of `name`, or of
      `name_library`, and of the blocks that it depends on.

    With a layout generator, also for each PDK:

    * `name_<pdk>_layout`: the layout, `name_<pdk>.gds`, and its cells as
      data, `name_<pdk>_cells.binpb` (a binary Library, whose cells report
      the dummy transistors they draw); the golden test's canonical form
      of it, `name_<pdk>_drawing.binpb` (a binary Drawing,
      ic/ledare/layout/golden.proto); the netlist that LVS compares it
      with, `name_<pdk>.spice`, the schematic's with the cells' dummies
      (see ic/ledare/layout/dummies.py); and its circuit,
      `name_<pdk>_circuit.binpb` (a binary Package). A rule draws it with
      the layout generator from the parameters on the PDK, which it reads
      from `name`'s LedareBlockInfo, and returns them as LedareLayoutInfo
      (ic/ledare/layout/layout.bzl), from which the rules below read them:
      the checks that measure the layout read what it drew rather than
      drawing it again, and a layout that can't be drawn fails it and
      them.
    * `name_<pdk>_lvs_report`: LVS of the layout against the schematic, a build
      action: its LvsReport, `name_<pdk>_lvs_report.binarypb`, and netgen's
      report, `name_<pdk>_lvs.report`. It succeeds whether or not they match.
    * `name_<pdk>_drc_report`: DRC of the layout with the decks that the
      PDK's descriptor names, a build action: its DrcReport,
      `name_<pdk>_drc_report.binarypb`, with each deck, its kind and
      options and what each found, its rules by their names, and
      KLayout's report of where each violation is,
      `name_<pdk>_drc_files/drc.lyrdb`. It succeeds whether or not the
      layout passes, and fails, with the decks' logs, where a deck does.
    * `name_<pdk>_drc` and `name_<pdk>_lvs`: tests that the layout passes DRC
      and LVS (ic/ledare/layout/reading.py). Each reads its report, prints
      it, and writes it as a DrcReport
      or LvsReport textproto to the test's undeclared outputs, with
      KLayout's `drc/drc.lyrdb` or netgen's report. Rules write their arguments
      (`name_<pdk>_drc_arguments`, `name_<pdk>_lvs_arguments`) from DRC's
      LedareDrcInfo and LVS's LedareLvsInfo.
    * `name_<pdk>_extraction`: the netlist extracted from the layout, with
      parasitic capacitances and wire resistance, and with the schematic's
      net names, `name_<pdk>_extracted.spice`. It runs at the same time as
      LVS.

    Each of the checks below is, as DRC is, a build action that writes its
    report, binary, `name_<pdk>_<check>_report.binarypb`, whether or not
    the layout passes, without what the block lists, and a small test that
    reads it (ic/ledare/layout/reading.py, a program that contains no
    action's code and that no action's contains), judges it by what the
    block lists (`known_mismatches`,
    `known_overcurrents`, `no_electromigration_check`), prints it and
    writes it, marked, as textproto to the test's undeclared outputs; so
    the check runs once, for its test and for anything else that reads its
    report, and editing what the block lists reruns only the test. The
    actions run on one CPU, with no deadline of their own: a command's
    outer timeout stops one that hangs (decisions/verification.md, "Every
    check of a layout is a build action that writes its report, ...").

    * `name_<pdk>_symmetry`: a test of explicit electrical intents: equality
      of mirror-related parasitics where ParasiticSymmetry requests it,
      and the wiring drops/coupling requested for matched groups,
      the drops at the operating point
      that the spec names (see ic/ledare/layout/mirror.py), but for the
      rules that `known_mismatches` lists. It reads the SymmetryReport of
      `name_<pdk>_symmetry_report`. Rules build the check's simulations
      (`name_<pdk>_symmetry_simulations`) and its report, which its own
      program plans and writes (`name_<pdk>_symmetry_plan_tool`), from the
      LedareBlockInfo of `name` and the layout's LedareLayoutInfo, and the
      test's arguments (`name_<pdk>_symmetry_arguments`) from the report
      and the LedareBlockInfo of `name`.
    * `name_<pdk>_matching`: a test that the layout does what the geometric intents of
      the schematic's matched groups ask of it, and of the blocks it places,
      measured from the transistor fingers of the cells that
      `name_<pdk>_layout` drew (see ic/ledare/layout/matching.py), but for
      the rules that `known_mismatches` lists. It reads the MatchingReport
      of `name_<pdk>_matching_report`, which the check's program
      (`name_<pdk>_matching_tool`) writes. A placed block's shortfall that
      the cell its own matching test checks has by itself is that test's;
      the check knows those cells from the layout and parameters of every
      block that the block depends on. The test fails for a cell placed
      that another block's code made and that no test of its own checks,
      which only a module of the block's own code may be, the check knowing
      whose code each is from those blocks, as the children test does: it
      draws those blocks' cells in its process, to compare them with those
      placed. Rules write the report's arguments from the LedareBlockInfo
      of `name` and of those blocks, and the layout's LedareLayoutInfo, and
      the test's (`name_<pdk>_matching_arguments`) from the report and the
      LedareBlockInfo of `name`.
    * `name_<pdk>_electromigration`: a test that the current in the layout's
      wires and cuts, at each DC state and over each activity's period that
      the block's spec declares, at every MOSFET corner with every passive
      corner and each supply that the use's requirements state (a field of
      type `ledare.Lifetime`), is within the PDK's limits at the
      junction temperature that they state, but for the shortfalls
      that `known_overcurrents` lists; or, where its
      target lists `no_electromigration_check`, that it is unchecked (see
      ic/ledare/layout/electromigration). It reads the
      ElectromigrationReport of `name_<pdk>_electromigration_report`,
      which measures the cells and the circuit that `name_<pdk>_layout`
      drew and says what the spec declares, which the test judges, needing
      none of the block's code.
      Rules build the check's simulations
      (`name_<pdk>_electromigration_simulations`) and its report, which its
      own program plans and writes (`name_<pdk>_electromigration_plan_tool`),
      from the LedareBlockInfo of `name` and the layout's LedareLayoutInfo,
      and the test's arguments (`name_<pdk>_electromigration_arguments`)
      from the report and the LedareBlockInfo of `name`.
    * `name_<pdk>_postlayout`: the spec test, with the extracted netlist as the
      block under test. If the layout doesn't pass LVS, it fails to build,
      without simulating: its planning and reports fail, naming the LVS
      test (decisions/verification.md, "A generated layout that fails LVS
      fails the build"). Its simulations
      (`name_<pdk>_postlayout_simulations`) and reports
      (`name_<pdk>_postlayout_report`) are built as `name_<pdk>`'s are.
    * `name_<pdk>_render`: the layout rendered as an image, `name_<pdk>.png`,
      to look at. Tagged "manual": `bazel build` it by name. See "Looking at
      a layout" in ic/ledare/docs/writing_a_block.md.
    * `name_<pdk>_gds`: the layout, for use outside the package. The targets
      above are private to the package, so this is the only way to use the
      layout elsewhere. If the block is known to fail post-layout on the PDK,
      building it fails with the reason, and if it has no spec, saying so.

    With `qualification_table`, also:

    * `name_qualification_table_check`: a test that the table is the
      datasheet of the spec checks' reports (ic/ledare/spec/datasheet.py)
      on every PDK, before layout and after it, which it reads from their
      actions. For a block with `known_postlayout_failures` it is tagged
      "manual", as the post-layout tests that it reads the reports of
      are, so that `bazel test //...` skips it; run it by name.
    * `name_qualification_table`: `bazel run` it with `-- --update` to
      write the table from those reports, which it builds first. It
      doesn't read the table, so it writes a block's first one too.

    and once, for all PDKs:

    * `name_layout_golden`: a test that what the layout generator draws from
      the parameters on each PDK has the hashes in
      `name_layout_golden.textproto` (or `layout_golden`), and that the
      transistors' fingers recognised in each layout are the schematic's (see
      ic/ledare/layout/fingers.py); `bazel run` it with `-- --update` to
      write the file (which leaves a failure for fingers as it is). It
      draws nothing: it reads the Drawing, cells and circuit that
      `name_<pdk>_layout` wrote on each PDK. A rule writes its arguments
      (`name_layout_golden_arguments`) from the LedareBlockInfo of `name`
      and the layouts' LedareLayoutInfo. See `layout_golden_test`, and
      "Changing what layout code draws" in ic/ledare/docs/layout.md.

    Args:
      name: Name of the block.
      srcs: The block's own Python files: its spec, and its generator, bench
        and layout generator unless another block's library in `deps`
        provides them. Each file is in one block's `srcs`.
      generator: The schematic generator, as "module:function", where module
        is a file in this package without ".py", e.g. "inverter:inverter".
      spec: The spec class, as "module:Class", e.g.
        "inverter_spec:InverterSpec", or None for a block without one, as
        work before a spec: it then has the checks that need no spec, not
        the spec checks, before or after layout, requirements or a sweep;
        and `name` fails to build, saying so, so that nothing uses a block
        that nothing can judge, as for `known_postlayout_failures`.
      layout: The layout generator, as "module:function", or None. Its file
        is in this package, in `srcs` or in another block's library in
        `deps`.
      known_postlayout_failures: Dict from PDK name to why the block is known
        to fail its spec post-layout on that PDK, which mustn't be blank. Its `name_<pdk>_postlayout`
        test is tagged "manual", so that `bazel test //...` skips it until the
        design is fixed; it can still be run by name. So is the
        qualification table's check, which reads its report. Its `name_<pdk>_gds`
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
      known_overcurrents: Dict from PDK name to the nets whose wires or cuts
        the block's layout lets carry more than the PDK's electromigration
        limits there, on purpose until fixed: a dict from a net to a dict
        from a layer ("m3", "via1", "contact") to a dict of `at_most`, the
        worst ratio of the layer's worst wire to its limit that it accepts,
        a number above 1, and `why`, which mustn't be blank. Its
        `name_<pdk>_electromigration` test fails, naming them, on a wire
        over its limit on a net and layer that isn't listed, on a listed one
        whose worst exceeds `at_most`, on one that no longer falls short,
        and on an entry that names no net or layer that carries current.
        It isn't tagged manual, so the block's other nets stay checked.
      no_electromigration_check: Why the electromigration test checks
        nothing, a fact of the use, the same on every PDK: the block's spec
        declares no DC state and no activity (`no_operating_point` and
        `no_activity` in its class statement), or the block has no spec, so
        the check has nothing to read. The test requires it there and
        refuses it where the spec declares either,
        so that it can't go stale; and reports the block as unchecked, with
        the reason, which mustn't be blank. Only of a block with a layout.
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
        for a block whose spec declares `NoRequirements`, which requires
        nothing, as Ledare's fixtures' specs do.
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
        modules only so. A block with a layout places its children's cells,
        so each child must have a layout too, or the block's parameters
        fail to build, naming it. A field is one message: a repeated field
        or a map can't be named by one target.
      deps: Further dependencies, e.g. the proto library of the block's
        parameters, and other blocks.
      size: Size of the layout's golden test (default small), which reads
        the layout that its layout action drew rather than drawing it. The
        block's other tests, such as its children and purity tests, stay
        small, and so do its spec tests and its layout's checks, which only
        read their reports, whose actions have no deadline of their own. A
        variant (`ledare_variant`) doesn't inherit it.
      shard_count: Shards of each spec check (default 1), each a build
        action on one CPU, with no deadline of its own (a command's outer
        timeout stops one that hangs; decisions/netlists_and_simulation.md,
        "A simulation pool's actions and a spec check's report actions have
        no deadline of their own"), among
        which the methods at their conditions are dealt.
      simulations: simulation_schedule(...) options for the shared pool:
        maximum stage depth and planning batches. Solver sessions are
        deduplicated before check sharding; every solve uses one CPU.
      visibility: Visibility of `name`, the block.
      layout_golden: Golden file's path within the package (default
        name_layout_golden.textproto); may include a subdirectory. Only
        with a `layout`.
      qualification_table: The path within the package of the block's
        qualification table, generated from its spec reports (e.g.
        "qualification.md"), which `name_qualification_table_check`
        checks, or None for a block that publishes none. Only with a
        `spec`.
    """
    processes = _processes(name, {
        "parameters": parameters,
        "parameters_files": parameters_files,
        "requirements": requirements,
        "requirements_files": requirements_files,
    })
    _check_children(name, children)
    package = native.package_name()
    generator_module, _, generator_function = generator.partition(":")
    if not spec:
        if requirements_files or requirements:
            fail("requirements_files and requirements: %s has no spec, whose requirements message they would be" % name)
    spec_module, _, spec_class = (spec or "").partition(":")
    layout_module, _, layout_function = (layout or "").partition(":")
    layout_reference = _module(package, layout_module) + ":" + layout_function

    _check_known(name, processes, bool(layout), known_postlayout_failures, known_asymmetries, known_mismatches, known_overcurrents, no_electromigration_check)
    if layout_golden != None and not layout:
        fail("layout_golden: %s has no layout, whose golden this would be" % name)

    required = sorted({pdk: None for pdk in list(requirements_files) + list(requirements)})
    if required and required != sorted(processes):
        fail("requirements_files and requirements: %s has parameters on %s, but requirements on %s" % (
            name,
            ", ".join(sorted(processes)),
            ", ".join(required),
        ))

    # Each PDK's parameters, which every target of the block uses, and its
    # tests and binaries read through `name_parameters`.
    code = ":" + name + "_code"
    parameters_files = _merged_parameters(name, package, generator, processes, parameters_files, parameters, code, children, bool(layout))

    library, library_visibility = _library(name, package, visibility, known_postlayout_failures, spec = bool(spec))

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
        known_overcurrents = {pdk: json.encode(nets) for pdk, nets in known_overcurrents.items()},
        no_electromigration_check = no_electromigration_check or "",
        stages = schedule.stages,
        planning_batches = schedule.planning_batches,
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
        visibility = library_visibility,
        qualification_table = qualification_table,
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
        has_layout = True,
        known_postlayout_failures = {},
        known_asymmetries = {},
        known_mismatches = {},
        known_overcurrents = {},
        no_electromigration_check = None,
        size = "small",
        shard_count = 1,
        simulations = None,
        visibility = None,
        layout_golden = None,
        qualification_table = None):
    """A declared parameter set of a block, and every check of the block at it.

    A variant is the block at other parameters, or for a use with other
    requirements: the buffer's second stage, three times the inverter, is
    `ledare_variant(name = "inverter_x3", block = "//ic/blocks/inverter",
    ...)` in the buffer's package. It has the block's code, schematic,
    spec and layout generator, if the block has one, which it reads from
    the block's LedareBlockInfo, and parameters and requirements of its
    own, which merge over the block's on each process: the block's built
    file first, then the variant's file, then its dict, as `parameters`
    merges over a file in `ledare_block`. In the package of the block
    whose parameters message it is (its `owner`, also for a variant of a
    variant), a variant may set any parameter; elsewhere, only the fields
    that the block exposes, `[(ledare.variant) = true]` on the fields of
    its parameters message, which the build checks. It may change any
    requirement, and set none of the fields that the block's children fill
    in, which the build fills in from the block's children.

    Its targets are its block's, with the same names, made from the
    variant's `name` as `ledare_block` makes a block's from its own
    (`name`, `name_<pdk>`, `name_<pdk>_parameters`,
    `name_<pdk>_requirements`, `name_parameters`, `name_<pdk>_children`
    and `name_sweep`, and for a block with a layout, the layout's and its
    checks, the spec after layout, `name_<pdk>_gds` and
    `name_layout_golden`; see `ledare_block`), but none of a block's code:
    no `name_code`, binaries or purity test. Which they are is chosen when
    BUILD files load, and a variant's can't read its block's, so a variant
    of a block without a layout states `has_layout = False`; its parameters
    and requirements, which every target of it reads, fail to build, naming
    the block and the fix, if that disagrees with the block. So adding a
    layout to a block, or removing one, breaks each variant of it that
    doesn't say so, in every package, until it does.

    * `name` is a rule that forwards the block's target, so that what
      depends on the variant imports the block's code, and returns
      LedareBlockInfo, with the block's code's entry points and binaries,
      its children, and the variant's own files and known failures. If the
      variant is known to fail its spec post-layout on any PDK, `name`
      instead fails to build, giving the reason, and the variant is
      `name_library`, which only its own package and scratch code can use.
      A variant of a block that is known to fail post-layout, or has no
      spec, fails to build, as the block's `name` does.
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
      has_layout: Whether the block has a layout, as its `layout` says:
        True, the default, for one that has, whose layout the variant
        draws and checks; False for one with only a schematic, a bench and
        a spec, whose variant has only the targets before layout, as the
        block has, and takes neither `known_*` nor `layout_golden`, which
        are of a layout.
      known_postlayout_failures: As `ledare_block`'s, for the variant: no
        reason is the block's, as each is a claim about its sizes.
      known_asymmetries: As `ledare_block`'s, for the variant.
      known_mismatches: As `ledare_block`'s, for the variant.
      known_overcurrents: As `ledare_block`'s, for the variant.
      no_electromigration_check: As `ledare_block`'s, for the variant, a use
        of its own: not the block's.
      size: Size of the variant's layout's golden test (default small), as
        `ledare_block`'s `size` says. It isn't inherited from the block: a
        variant of a block that needs another states it too.
      shard_count: Shards of each spec check (default 1), as
        `ledare_block`'s `shard_count` says.
      simulations: simulation_schedule(...) options for the spec checks'
        pools, or None for the block's. Stated, they replace the block's
        whole schedule: what they leave out is Ledare's default, not the
        block's.
      visibility: Visibility of `name`, the variant.
      layout_golden: Golden file's path within the package (default
        name_layout_golden.textproto); may include a subdirectory. Not
        with `has_layout = False`.
      qualification_table: The path within the package of the variant's
        qualification table, as `ledare_block`'s `qualification_table`.
    """
    if type(block) != "string":
        fail("block: %s's block is a %s, not the label of a block's target" % (name, type(block)))
    if type(has_layout) != "bool":
        fail("has_layout: %s's has_layout is a %s, not whether its block has a layout, True or False" % (name, type(has_layout)))
    processes = _processes(name, {
        "parameters": parameters,
        "parameters_files": parameters_files,
        "requirements": requirements,
        "requirements_files": requirements_files,
    }, variant = True)
    _check_known(name, processes, has_layout, known_postlayout_failures, known_asymmetries, known_mismatches, known_overcurrents, no_electromigration_check)
    if not has_layout:
        if layout_golden != None:
            fail("layout_golden: %s states has_layout = False, so it has no layout, whose layout_golden this would be" % name)
    package = native.package_name()
    library, library_visibility = _library(name, package, visibility, known_postlayout_failures)

    # Its parameters and requirements on each process, over its block's,
    # which its checks read, and its tests and binaries through
    # `name_parameters`.
    built = {"parameters": {}, "requirements": {}}
    for pdk in processes:
        source = "//%s:%s on %s" % (package, name, pdk)
        target = name + "_" + pdk + "_parameters"
        _block_parameters(
            name = target,
            block = block,
            pdk = pdk,
            file = parameters_files.get(pdk),
            layoutless = not has_layout,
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
            layoutless = not has_layout,
            values = json.encode(requirements[pdk]) if pdk in requirements else "",
            source = source,
        )
        built["requirements"][pdk] = ":" + target
    schedule = simulations or struct(stages = 0, planning_batches = 0)

    # The variant: its block's code, and what its checks are built from.
    _block(
        name = library,
        deps = [block],
        block = "//%s:%s" % (package, name),
        processes = processes,
        parameters_files = built["parameters"],
        requirements_files = built["requirements"],
        known_mismatches = {pdk: json.encode(groups) for pdk, groups in known_mismatches.items()},
        known_overcurrents = {pdk: json.encode(nets) for pdk, nets in known_overcurrents.items()},
        no_electromigration_check = no_electromigration_check or "",
        stages = schedule.stages,
        planning_batches = schedule.planning_batches,
        visibility = library_visibility,
    )

    # Every check of its block, as a block's are made.
    _block_checks(
        name = name,
        block = ":" + library,
        processes = processes,
        layout = has_layout,
        golden = layout_golden or name + "_layout_golden.textproto",
        size = size,
        shard_count = shard_count,
        known_postlayout_failures = known_postlayout_failures,
        known_asymmetries = known_asymmetries,
        visibility = library_visibility,
        qualification_table = qualification_table,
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

def _merged_parameters(name, package, generator, processes, parameters_files, parameters, code, children, layout):
    """The parameter files that the block's targets use, by PDK.

    Each is `name_<pdk>_parameters`: for a parent, a file built from its
    file of `parameters_files` and its values of `parameters`, if it has
    them, with its children's filled in (`_block_parameters`), which fails
    for a child without a layout where the parent has one (`layout`); else, where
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
                layoutless = not layout,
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
    drc = ctx.attr.drc[LedareDrcInfo]
    out = _arguments_file(ctx, [
        "drc",
        "--report=" + _rlocationpath(ctx, drc.report),
        "--files=" + _rlocationpath(ctx, drc.files),
    ])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, drc.report, drc.files]),
    )]

# The DRC test's arguments, a file of them, one a line, which the test reads
# (`@` and its path in the runfiles; see ic/ledare/layout/reading.py): DRC's
# report and the directory of KLayout's report of where each violation is,
# from its LedareDrcInfo, with them in its runfiles.
_drc_arguments = rule(
    implementation = _drc_arguments_impl,
    attrs = {
        # The layout's `name_<pdk>_drc_report`.
        "drc": attr.label(mandatory = True, providers = [LedareDrcInfo]),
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

def _layout_targets(name, block, pdk, known_failure = None, spec = True):
    """A block's layout on `pdk`, what checks it, and its GDS for others.

    The layout's rule reads the layout generator, its binary and the
    parameters on `pdk` from the block's LedareBlockInfo, and the rules that
    check the layout read its files from its LedareLayoutInfo
    (ic/ledare/layout/layout.bzl): DRC and LVS are build actions, whose
    reports their tests read. What is chosen when BUILD files load is
    stated here: the targets' names and their outputs', which other targets
    name as files, the tests' sizes and dependencies, and whether the block
    is known to fail post-layout or has a spec. Whether the block has a layout is known then
    too: call this only for one that has. See `ledare_block` for each
    target.

    Args:
      name: The targets' prefix, `<block>_<pdk>`.
      block: The block's `name` (`name_library` for a known post-layout
        failure, or for a block without a spec), which returns its
        LedareBlockInfo.
      pdk: The process, one of the block's.
      known_failure: Why the block is known to fail its spec post-layout on
        `pdk`, which `name_gds` then fails to build with, or None.
      spec: Whether the block has a spec: without one, nothing can judge
        it, so `name_gds` fails to build, saying so.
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
        drawing = name + "_drawing.binpb",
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
        without_spec = not spec,
        # Not built by `bazel build //...`, only by what needs it.
        tags = ["manual"] if known_failure != None or not spec else [],
    )

    # DRC runs whichever of Magic and KLayout the PDK's descriptor names,
    # with the PDK's decks, as a build action, as LVS does; the DRC test
    # reads its report.
    layout_drc(
        name = name + "_drc_report",
        layout = layout,
        report = name + "_drc_report.binarypb",
        files = name + "_drc_files",
        visibility = private,
    )
    _drc_arguments(
        name = name + "_drc_arguments",
        testonly = True,
        drc = ":" + name + "_drc_report",
        tags = ["manual"],
        visibility = private,
    )
    py_test(
        name = name + "_drc",
        size = "small",
        main_module = "ic.ledare.layout.reading",
        args = ["@$(rlocationpath :" + name + "_drc_arguments)"],
        data = [":" + name + "_drc_arguments"],
        deps = ["//ic/ledare/layout:reading"],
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
        main_module = "ic.ledare.layout.reading",
        args = ["@$(rlocationpath :" + name + "_lvs_arguments)"],
        data = [":" + name + "_lvs_arguments"],
        deps = ["//ic/ledare/layout:reading"],
    )

def _symmetry_report_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    simulations = ctx.attr.simulations[SimulationsInfo]
    files = [
        extracted_netlist(ctx.label, layout, ctx.attr.extraction[LedareExtractionInfo]),
        layout.circuit,
        info.parameters_files[pdk],
    ] + ([info.requirements_files[pdk]] if info.spec else [])
    report = ctx.actions.declare_file(ctx.label.name + ".binarypb")

    # A block without a spec declares no DC state and has no requirements;
    # the check, given no --spec, says so of the drops.
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
            "symmetry-report",
            "--extracted=" + files[0].path,
            "--circuit=" + files[1].path,
            "--pdk=" + pdk,
            "--generator=" + info.generator,
        ] + (["--spec=" + info.spec] if info.spec else []) + [
            "--parameters-file=" + files[2].path,
        ] + (["--requirements-file=" + files[3].path] if info.spec else []) + [
            "--simulation-manifest=" + simulations.manifest.path,
        ] + [
            "--simulation-results=" + result.path
            for result in simulations.results
        ] + [
            "--simulation-mismatch-results=" + result.path
            for result in simulations.mismatch_results
        ] + ["--report=" + report.path],
        inputs = files + [simulations.manifest] + simulations.results + simulations.mismatch_results,
        outputs = [report],
        mnemonic = "LedareSymmetryReport",
        progress_message = "Comparing the parasitics of %{label}",
    )
    return [DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report]))]

# The symmetry check's report, `<name>.binarypb`, a build action that writes
# it whether or not the layout passes (`symmetry-report` of
# ic/ledare/layout/check.py, its pool's planner): of the netlist extracted
# from the layout, from its extraction's LedareExtractionInfo, which must be
# of the layout, and the layout's circuit and process, from its
# LedareLayoutInfo; with the block's generator, spec, parameters and
# requirements on the process, from its LedareBlockInfo, and the
# calibration's simulations, from the pool; not what the block lists, which
# its test reads.
_symmetry_report = rule(
    implementation = _symmetry_report_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The layout's `name_<pdk>_extraction`.
        "extraction": attr.label(mandatory = True, providers = [LedareExtractionInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The check's program, ic/ledare/layout/check.py as a binary that
        # imports the block's code and its PDK: the one that plans
        # `simulations`.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
    },
)

def _symmetry_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    check_process(info, ctx.attr.pdk)
    report = ctx.file.report
    out = _arguments_file(ctx, [
        "symmetry",
        "--report=" + _rlocationpath(ctx, report),
    ] + _known_arguments(info, ctx.attr.pdk, "symmetry"))
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, report]),
    )]

# The symmetry test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see ic/ledare/layout/reading.py):
# the check's report, and the parasitic rules of the block's
# `known_mismatches` on the process, from its LedareBlockInfo. With the
# report in its runfiles.
_symmetry_arguments = rule(
    implementation = _symmetry_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
        # The layout's `name_<pdk>_symmetry_report`.
        "report": attr.label(mandatory = True, allow_single_file = [".binarypb"]),
    },
)

def _matching_report_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    if ctx.attr.parameters:
        parameters = ctx.attr.parameters[_ParametersInfo]
        if pdk not in parameters.files:
            fail("%s has no parameters on %s, only on %s" % (parameters.source, pdk, ", ".join(parameters.processes)))
        parameters_file = parameters.files[pdk]
    else:
        check_process(info, pdk)
        parameters_file = info.parameters_files[pdk]
    if not ctx.attr.layout:
        check_layout(info)

    # The block's own layout, which its layout action drew: the check reads
    # its cells rather than drawing it. Another layout that the block keeps
    # no layout action draws, so the check draws it.
    cells = []
    if ctx.attr.drawn:
        if ctx.attr.layout or ctx.attr.parameters:
            fail("%s: the matching check of the block's layout action (`drawn`) measures the block's own layout at its own parameters, so it takes no `layout` or `parameters`" % ctx.label)
        drawn = ctx.attr.drawn[LedareLayoutInfo]
        process = layout_process(ctx.label, info, drawn)
        if process != pdk:
            fail("%s: the layout is %s's on %s, not on %s" % (ctx.label, info.block, process, pdk))
        cells = [drawn.cells]
    tested = [
        (layout, file)
        for layout, process, file in ctx.attr.block[_DependedOnInfo].blocks.to_list()
        if process == pdk
    ]
    report = ctx.actions.declare_file(ctx.label.name + ".binarypb")
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
            "report",
            "--layout=" + (ctx.attr.layout or info.layout),
            "--parameters-file=" + parameters_file.path,
            "--pdk=" + pdk,
        ] + ["--cells=" + file.path for file in cells] + [
            "--tested=%s|%s" % (layout, file.path)
            for layout, file in tested
        ] + _other_arguments(ctx.attr.block) + ["--report=" + report.path],
        inputs = [parameters_file] + cells + [file for _, file in tested],
        outputs = [report],
        mnemonic = "LedareMatchingReport",
        progress_message = "Measuring the matched groups of %{label}",
    )
    return [DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report]))]

# The matching check's report, `<name>.binarypb`, a build action that
# writes it whether or not the layout passes (`report` of
# ic/ledare/layout/matching.py, run by `runner`): of the block's layout
# generator and parameters on the process, from its LedareBlockInfo; as
# `--cells`, the cells that the block's layout action drew, from its
# LedareLayoutInfo, which the check reads rather than drawing the layout; as
# `--tested`, the layout and parameter file on the process of every block
# that the block depends on, its own after theirs, which their own tests
# check; and as `--other`, whose code each other block that it depends on
# is, as the children test gets them, so that a cell that another block's
# code made and that no test of its own checks fails it; as the
# `_depended_on` aspect gathers them. Or of another layout that the block
# keeps (`layout_matching_test`), at the block's parameters or at a
# parameters library's, which the check draws. Not what the block lists,
# which its test reads.
_matching_report = rule(
    implementation = _matching_report_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo], aspects = [_depended_on]),
        # The block's `name_<pdk>_layout`, whose cells the check reads; None
        # for another layout that the block keeps, which the check draws.
        "drawn": attr.label(providers = [LedareLayoutInfo]),
        # Another layout generator than the block's, "module:function" with
        # the module's dotted path.
        "layout": attr.string(),
        # A parameters library, whose parameters on the process are drawn
        # in place of the block's.
        "parameters": attr.label(providers = [_ParametersInfo]),
        "pdk": attr.string(mandatory = True),
        # The check's program, ic/ledare/layout/matching.py as a binary that
        # imports the block's code and its PDK's descriptor.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
    },
)

def _matching_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    known = json.decode(ctx.attr.known) if ctx.attr.known else info.known_mismatches.get(ctx.attr.pdk, {})
    report = ctx.file.report
    out = _arguments_file(ctx, [
        "matching",
        "--report=" + _rlocationpath(ctx, report),
    ] + [
        "--known=" + entry
        for entry in _known_entries(_read_by("matching", known))
    ])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, report]),
    )]

# The matching test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see ic/ledare/layout/reading.py):
# the check's report, and the rules of the block's `known_mismatches` on the
# process that the test reads, from its LedareBlockInfo, or of another
# layout that the block keeps (`layout_matching_test`), its own. With the
# report in its runfiles.
_matching_arguments = rule(
    implementation = _matching_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The shortfalls on the process, as json.encode gives a dict from
        # group to rule to why, in place of the block's; "" for the
        # block's.
        "known": attr.string(),
        "pdk": attr.string(mandatory = True),
        # The check's `<name>_report`.
        "report": attr.label(mandatory = True, allow_single_file = [".binarypb"]),
    },
)

def _matching_check(name, block, pdk, deps, drawn = None, layout = None, known = None, parameters = None):
    """A matching check: its program, its report and its test.

    Args:
      name: The test; its targets are `name_tool`, `name_report` and
        `name_arguments`.
      block: The block's `name`.
      pdk: The process.
      deps: The program's dependencies beside the check's: the block, its
        PDK's descriptor, and a parameters library.
      drawn: The block's `name_<pdk>_layout`, whose cells the check reads,
        or None for another layout that the block keeps.
      layout: That layout's generator, "module:function", or None.
      known: Its shortfalls, as json.encode gives them, or None for the
        block's own.
      parameters: A parameters library, or None.
    """
    private = ["//visibility:private"]

    # The check's program, which imports the block's code and its PDK's
    # descriptor, and draws its children's cells, or another layout that
    # the block keeps, in its process.
    py_binary(
        name = name + "_tool",
        testonly = True,
        main_module = "ic.ledare.layout.matching",
        deps = ["//ic/ledare/layout:matching"] + deps,
        tags = ["manual"],
        visibility = private,
    )
    _matching_report(
        name = name + "_report",
        testonly = True,
        block = block,
        drawn = drawn,
        layout = layout,
        parameters = parameters,
        pdk = pdk,
        runner = ":" + name + "_tool",
        tags = ["manual"],
        visibility = private,
    )
    _matching_arguments(
        name = name + "_arguments",
        testonly = True,
        block = block,
        known = known,
        pdk = pdk,
        report = ":" + name + "_report",
        tags = ["manual"],
        visibility = private,
    )
    py_test(
        name = name,
        size = "small",
        main_module = "ic.ledare.layout.reading",
        args = ["@$(rlocationpath :" + name + "_arguments)"],
        data = [":" + name + "_arguments"],
        deps = ["//ic/ledare/layout:reading"],
    )

def layout_matching_test(name, block, pdk, layout, known_mismatches = {}, parameters = None):
    """The matching test of another layout that a block keeps, on `pdk`.

    The check that the block's `name_<pdk>_matching` is (ic/ledare/layout/
    matching.py), of `layout` in place of the block's layout generator, with
    the shortfalls that it states, at the block's parameters or at those of
    a parameters library: the StrongARM's four tracks' picture, and the
    double tail's authored construction at its own sizes. Its report,
    `name_report`, is a build action that draws the layout and measures it,
    and the test reads it, as the block's own check is; rules write their
    arguments from the block's LedareBlockInfo and the library's files.

    Args:
      name: the test.
      block: the block's `name`, e.g. ":strongarm", whose package holds the
        layout's file.
      pdk: the process.
      layout: the layout generator, as "module:function" in the block's
        package.
      known_mismatches: the rules of matching that the layout falls short
        of on `pdk`, as one PDK's of `ledare_block`'s `known_mismatches`,
        which the test reads.
      parameters: a parameters library, such as
        ":double_tail_authored_parameters", or None for the block's
        parameters.
    """
    block_package = native.package_relative_label(block).package
    _matching_check(
        name = name,
        block = block,
        pdk = pdk,
        deps = [
            block,
            "//ic/ledare/pdk:" + pdk + "_descriptor",
        ] + ([parameters] if parameters else []),
        layout = _layout_reference(block_package, layout),
        known = json.encode(known_mismatches),
        parameters = parameters,
    )

def _electromigration_report_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    simulations = ctx.attr.simulations[SimulationsInfo]
    files = [layout.cells, layout.circuit, info.parameters_files[pdk]] + (
        [info.requirements_files[pdk]] if info.spec else []
    )

    # A block without a spec declares no DC state or activity and has no
    # requirements; the check, given no --spec, reports it unchecked. A
    # parent's children say whose cells hold the wires that fall short.
    children = _child_arguments(info.children, pdk, _path)
    report = ctx.actions.declare_file(ctx.label.name + ".binarypb")
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
            "report",
            "--cells=" + files[0].path,
            "--circuit=" + files[1].path,
            "--pdk=" + pdk,
            "--block=" + info.block,
            "--generator=" + info.generator,
        ] + (["--spec=" + info.spec] if info.spec else []) + [
            "--parameters-file=" + files[2].path,
        ] + (["--requirements-file=" + files[3].path] if info.spec else []) + children.args + [
            "--simulation-manifest=" + simulations.manifest.path,
        ] + [
            "--simulation-results=" + result.path
            for result in simulations.results
        ] + [
            "--simulation-mismatch-results=" + result.path
            for result in simulations.mismatch_results
        ] + ["--report=" + report.path],
        inputs = files + children.files + [simulations.manifest] + simulations.results + simulations.mismatch_results,
        outputs = [report],
        mnemonic = "LedareElectromigrationReport",
        progress_message = "Measuring the current in the wires of %{label}",
        # Its networks of a large layout's nets, the current DAC's on
        # sky130A, took 553 MB.
        memory = 1024,
    )
    return [DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report]))]

# The electromigration check's report, `<name>.binarypb`, a build action
# that writes it whether or not the layout passes (`report` of
# ic/ledare/layout/electromigration/main.py, its pool's planner): of the
# cells and the circuit that the layout action drew and its process, from
# the layout's LedareLayoutInfo; with the block's label, generator, spec,
# parameters and requirements on the process, and its children, from its
# LedareBlockInfo; and the DC states' and the activities' simulations, from
# the pool. Not what the block lists, nor its target's opt-out, which its
# test reads.
_electromigration_report = rule(
    implementation = _electromigration_report_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The check's program, ic/ledare/layout/electromigration/main.py as
        # a binary that imports the block's code and its PDK: the one that
        # plans `simulations`.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
    },
)

def _electromigration_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    report = ctx.file.report

    # What a parent's children's own targets list there, by the child's
    # target, which tells which of the shortfalls in their cells are theirs
    # too; a child placed by two fields lists them once.
    known_children = {
        "%s|%s|%s|%s|%s" % (child.block, net, layer, entry["at_most"], entry["why"]): None
        for _, child in sorted(info.children.items())
        for net, layers in sorted(child.known_overcurrents.get(pdk, {}).items())
        for layer, entry in sorted(layers.items())
    }
    out = _arguments_file(ctx, [
        "electromigration",
        "--report=" + _rlocationpath(ctx, report),
        "--block=" + info.block,
    ] + (
        ["--no-electromigration-check=" + info.no_electromigration_check] if info.no_electromigration_check else []
    ) + [
        "--known=%s|%s|%s|%s" % (net, layer, entry["at_most"], entry["why"])
        for net, layers in sorted(info.known_overcurrents.get(pdk, {}).items())
        for layer, entry in sorted(layers.items())
    ] + ["--known-child=" + entry for entry in known_children])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, report]),
    )]

# The electromigration test's arguments, a file of them, one a line, which
# the test reads (`@` and its path in the runfiles; see
# ic/ledare/layout/reading.py): the check's report, which says
# what the spec declares; the block's label, its target's
# no_electromigration_check and its known_overcurrents on the process, and
# what each of its children's own targets lists there, by the child's
# target, from its LedareBlockInfo. With the report in its runfiles. The
# layout (`layout`) gives the process.
_electromigration_arguments = rule(
    implementation = _electromigration_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The layout's `name_<pdk>_electromigration_report`.
        "report": attr.label(mandatory = True, allow_single_file = [".binarypb"]),
    },
)

def _layout_checks(name, block, pdk, known_asymmetry):
    """The symmetry, matching and electromigration checks of a layout.

    Each check of a block's layout on `pdk` is a build action that writes
    its report whether or not the layout passes, and a test that reads it
    and judges it by what the block lists (decisions/verification.md,
    "Every check of a layout is a build action that writes its report,
    ..."). Rules build the symmetry and the electromigration checks'
    simulations, every check's report and every test's arguments from the
    block's LedareBlockInfo and the layout's LedareLayoutInfo, at analysis
    time; what is chosen when BUILD files load is stated here: the targets'
    names, the programs' dependencies (the PDK that each imports), and
    whether the layout is known to fail the symmetry test. The tests only
    read their reports, so they are small. See `ledare_block` for each
    test.

    Args:
      name: The targets' prefix, `<block>_<pdk>`, as `_layout_targets`'s,
        which makes the layout and its extraction.
      block: The block's `name` (`name_library` for a known post-layout
        failure, or for a block without a spec), which returns its
        LedareBlockInfo.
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
    # ic/ledare/layout/mirror.py. The planner is the check's own program, as
    # a spec check's is, which depends on the block's `name` and which the
    # pool and the report take as their runner.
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
        models = "//ic/ledare/pdk:" + pdk + "_models",
        mismatch_models = "//ic/ledare/pdk:" + pdk + "_mismatch_models",
        tags = ["manual"],
        visibility = private,
    )
    _symmetry_report(
        name = symmetry + "_report",
        testonly = True,
        block = block,
        layout = layout,
        extraction = extraction,
        runner = ":" + planner,
        simulations = ":" + pool,
        tags = ["manual"],
        visibility = private,
    )
    _symmetry_arguments(
        name = symmetry + "_arguments",
        testonly = True,
        block = block,
        pdk = pdk,
        report = ":" + symmetry + "_report",
        tags = ["manual"],
        visibility = private,
    )
    py_test(
        name = symmetry,
        size = "small",
        main_module = "ic.ledare.layout.reading",
        args = ["@$(rlocationpath :" + symmetry + "_arguments)"],
        data = [":" + symmetry + "_arguments"],
        deps = ["//ic/ledare/layout:reading"],
        tags = ["manual"] if known_asymmetry else [],
    )

    # How well the matched groups match, measured from the cells that the
    # layout action drew, as the golden test reads them; see
    # ic/ledare/layout/matching.py. The blocks that the block depends on,
    # each with the parameters that its own test checks it at, say which
    # placed cells' shortfalls are their own tests'; the check draws those
    # cells in its process, to compare them with those placed.
    _matching_check(
        name = name + "_matching",
        block = block,
        pdk = pdk,
        deps = [block, "//ic/ledare/pdk:" + pdk + "_descriptor"],
        drawn = layout,
    )

    # The current in the layout's wires and cuts at the block's DC states
    # and over its activities' periods, at every MOSFET corner with every
    # passive corner and its use's supplies, against the PDK's limits at its
    # use's temperature, from the cells that the layout action drew; see
    # ic/ledare/layout/electromigration. The planner is the check's own
    # program, as the symmetry check's is.
    electromigration = name + "_electromigration"
    planner = electromigration + "_plan_tool"
    py_binary(
        name = planner,
        testonly = True,
        main_module = "ic.ledare.layout.electromigration.main",
        deps = [block, "//ic/ledare/layout/electromigration:main", "//ic/ledare/pdk:" + pdk],
        tags = ["manual"],
        visibility = private,
    )
    pool = electromigration + "_simulations"
    electromigration_simulations(
        name = pool,
        testonly = True,
        block = block,
        layout = layout,
        runner = ":" + planner,
        models = "//ic/ledare/pdk:" + pdk + "_models",
        mismatch_models = "//ic/ledare/pdk:" + pdk + "_mismatch_models",
        tags = ["manual"],
        visibility = private,
    )
    _electromigration_report(
        name = electromigration + "_report",
        testonly = True,
        block = block,
        layout = layout,
        runner = ":" + planner,
        simulations = ":" + pool,
        tags = ["manual"],
        visibility = private,
    )
    _electromigration_arguments(
        name = electromigration + "_arguments",
        testonly = True,
        block = block,
        layout = layout,
        report = ":" + electromigration + "_report",
        tags = ["manual"],
        visibility = private,
    )
    py_test(
        name = electromigration,
        size = "small",
        main_module = "ic.ledare.layout.reading",
        args = ["@$(rlocationpath :" + electromigration + "_arguments)"],
        data = [":" + electromigration + "_arguments"],
        deps = ["//ic/ledare/layout:reading"],
    )

def _drawn_golden_arguments(ctx, info):
    """The arguments of a block's own golden test, which reads its layouts.

    Each of `ctx.attr.layouts` is the block's `name_<pdk>_layout` on one of
    `ctx.attr.processes`, in their order, whose Drawing, cells and circuit
    the test reads rather than drawing the layout itself.
    """
    if ctx.attr.parameters or ctx.attr.layout or ctx.attr.changes:
        fail("%s: a golden test that reads the block's layouts (`layouts`) draws nothing, so it takes no `parameters`, `layout` or `changes`" % ctx.label)
    if not info:
        fail("%s: %s is no block's `name`, which would return LedareBlockInfo, whose layouts a golden test reads" % (ctx.label, ctx.attr.block.label))
    check_layout(info)
    layouts = [layout[LedareLayoutInfo] for layout in ctx.attr.layouts]
    drawn = [layout_process(ctx.label, info, layout) for layout in layouts]
    if drawn != list(ctx.attr.processes) or sorted(drawn) != sorted(info.processes):
        fail("%s: %s has parameters on %s, but the golden test reads its layouts on %s, for %s" % (
            ctx.label,
            info.block,
            ", ".join(info.processes),
            ", ".join(drawn),
            ", ".join(ctx.attr.processes),
        ))
    args = []
    files = []
    for layout in layouts:
        for flag, file in (("--drawing", layout.drawing), ("--cells", layout.cells), ("--circuit", layout.circuit)):
            args.append("%s=%s=%s" % (flag, layout.pdk, _rlocationpath(ctx, file)))
            files.append(file)
    return struct(args = args, files = files)

def _golden_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo] if LedareBlockInfo in ctx.attr.block else None
    golden = [ctx.file.golden] if ctx.file.golden else []
    golden_args = ["--golden=" + _rlocationpath(ctx, file) for file in golden]
    if ctx.attr.layouts:
        drawn = _drawn_golden_arguments(ctx, info)
        out = _arguments_file(ctx, [
            "--source=" + ctx.attr.source,
            "--target=" + ctx.attr.target,
        ] + drawn.args + golden_args)
        return [DefaultInfo(
            files = depset([out]),
            runfiles = ctx.runfiles(files = [out] + drawn.files + golden),
        )]
    if bool(ctx.attr.processes) == bool(ctx.attr.parameters):
        fail("%s: a golden test takes `processes`, to draw the block's own parameters, or `parameters`, a parameters library, not %s" % (
            ctx.label,
            "both" if ctx.attr.processes else "neither",
        ))
    if ctx.attr.parameters:
        files = ctx.attr.parameters[_ParametersInfo].files
    elif not info:
        fail("%s: %s is no block's `name`, which would return LedareBlockInfo, so its golden test needs `parameters`" % (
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
    out = _arguments_file(ctx, [
        "--layout=" + layout,
        "--source=" + ctx.attr.source,
        "--target=" + ctx.attr.target,
    ] + [
        "--parameters-file=%s=%s" % (pdk, _rlocationpath(ctx, file))
        for pdk, file in files.items()
    ] + ["--changes=" + change for change in ctx.attr.changes] + golden_args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files.values() + golden),
    )]

# A golden test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see
# ic/ledare/layout/block_golden.py): of a block's own golden, the Drawing,
# cells and circuit that its layout action wrote on each process, from the
# layouts' LedareLayoutInfo; of another, the layout generator and the
# parameters on each process, from `block`'s LedareBlockInfo unless given,
# and the changes. And the golden file and the test's label. With the files
# in its runfiles.
_golden_arguments = rule(
    implementation = _golden_arguments_impl,
    attrs = {
        # A block's `name` (`name_library` for a known post-layout
        # failure, or for a block without a spec), or another library that
        # holds the layout generator.
        "block": attr.label(mandatory = True),
        "changes": attr.string_list(),
        # The golden file, if it exists yet.
        "golden": attr.label(allow_single_file = True),
        # The layout generator, "module:function" with the module's dotted
        # path, or "" for the block's.
        "layout": attr.string(),
        # The block's layouts, its `name_<pdk>_layout` on each of
        # `processes`, in their order, whose files the test reads rather
        # than drawing the layout: a block's own golden test. Not with
        # `layout`, `parameters` or `changes`.
        "layouts": attr.label_list(providers = [LedareLayoutInfo]),
        # A parameters library, whose files on each process are drawn in
        # place of the block's parameters.
        "parameters": attr.label(providers = [_ParametersInfo]),
        # The processes to draw the block's parameters on, all of them, in
        # the order of the arguments, without `parameters`.
        "processes": attr.string_list(),
        # The golden file's path in the workspace, which --update writes.
        "source": attr.string(mandatory = True),
        # The test's label, which the golden file names.
        "target": attr.string(mandatory = True),
    },
)

def layout_golden_test(
        name,
        block,
        processes = None,
        layout = None,
        parameters = None,
        golden = None,
        changes = [],
        size = "small",
        shard_count = 1):
    """A golden test of what a layout generator draws, in the test's process.

    The test draws the layout from the parameters on each process, or,
    given `changes`, the variants that they make of the parameters'
    `ledare.MosfetSize` fields instead, and checks the drawings' hashes
    against the golden file and the fingers recognised in each layout
    against the schematic (ic/ledare/layout/block_golden.py). Its arguments
    come from a rule, `name_arguments`, which reads the layout generator and
    the parameters from the block's LedareBlockInfo, or takes them as given.
    `bazel run` it with `-- --update` to write the file; `bazel run
    //ic/ledare/layout:golden_update` finds it by its tag, `layout_golden`,
    and updates it with the others. A block's package makes one for
    another layout that it keeps, and ic/framework_tests one of the size
    variants of a block's layout: layouts that no layout action draws.
    `ledare_block` makes a block's own, `name_layout_golden`, which reads
    what the block's layout actions drew rather than drawing it again
    (`_block_golden_test`). See "Changing what layout code draws" in
    ic/ledare/docs/layout.md.

    Args:
      name: the test.
      block: the block's `name`, e.g. "//ic/blocks/ota" or ":ota", whose
        LedareBlockInfo gives the layout generator and the parameters on
        each process; or, with `layout` and `parameters`, a library that
        holds the layout generator. Its package holds the layout's file.
      processes: the block's processes, all of them, on which the test
        draws the block's parameters, in this order; the test depends on
        their PDKs' descriptors. Not with `parameters`: given both, or
        neither, the rule that writes the test's arguments fails.
      layout: another layout generator than the block's, as
        "module:function", where module is a file in the block's package
        without ".py".
      parameters: a parameters library, whose parameters on each of its
        processes the test draws in place of the block's, such as
        `//ic/blocks/double_tail:double_tail_authored_parameters`
        (`parameters_library`); the test then depends on every PDK's
        descriptor. Not with `processes`.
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
        parameters = parameters,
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
        ] + ([parameters] if parameters else []) + [
            "//ic/ledare/pdk:" + pdk + "_descriptor"
            for pdk in (processes or PDKS)
        ],
        tags = ["layout_golden"],
    )

def _block_golden_test(name, block, prefix, processes, golden, size):
    """A block's own golden test, `name`, which reads its layouts.

    The block's layout action on each process, `<prefix>_<pdk>_layout`, has
    drawn the layout from its parameters there and written its Drawing,
    which gives the process's entry, and the cells and the circuit, in which
    the test recognises the fingers (ic/ledare/layout/block_golden.py). So
    the test draws nothing, and needs neither the block's code nor a PDK.
    A rule, `name_arguments`, writes its arguments from the layouts'
    LedareLayoutInfo. It is tagged `layout_golden`, as `layout_golden_test`
    tags the others, for `golden_update`.

    Args:
      name: The test, `<block>_layout_golden`.
      block: The block's `name` (`name_library` for a known post-layout
        failure, or for a block without a spec), which returns its
        LedareBlockInfo.
      prefix: The prefix of the layouts' targets, the block's name.
      processes: The block's processes, in the order of its entries.
      golden: The golden file's path in the package.
      size: The test's size.
    """
    package = native.package_name()
    found = native.glob([golden], allow_empty = True)
    arguments = name + "_arguments"
    _golden_arguments(
        name = arguments,
        testonly = True,
        block = block,
        processes = processes,
        layouts = [":%s_%s_layout" % (prefix, pdk) for pdk in processes],
        golden = found[0] if found else None,
        source = package + "/" + golden,
        target = "//" + package + ":" + name,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )
    py_test(
        name = name,
        size = size,
        main_module = "ic.ledare.layout.block_golden",
        args = ["@$(rlocationpath :" + arguments + ")"],
        data = [":" + arguments],
        deps = ["//ic/ledare/layout:block_golden"],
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

    # The children on each process, and whose code each other block that
    # the block depends on is, from which the sweep finds the cells that a
    # variant places that no target declares, as the children test does.
    for pdk in info.processes:
        passed = _child_arguments(info.children, pdk, lambda file: _rlocationpath(ctx, file), prefix = pdk + "=")
        args += passed.args
        files += passed.files
    args += _other_arguments(ctx.attr.block)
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
# generator, spec and layout generator, its parameters and requirements on
# each process, and its children on each, from its LedareBlockInfo; the
# label, declared generator and source modules of each other block that it
# depends on, which the `_depended_on` aspect gathers, as for the children
# test; and with a layout, the tools that check it. With the files in its
# runfiles. The macro gives the tools only to a block with a layout, which
# it knows when BUILD files load, so that a sweep without a layout doesn't
# depend on them.
_sweep_arguments = rule(
    implementation = _sweep_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo], aspects = [_depended_on]),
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

    # A block without a spec has no benches.
    if info.spec:
        files.append(info.requirements_files[pdk])
        args += [
            "--spec=" + info.spec,
            "--requirements-file=" + _rlocationpath(ctx, files[1]),
        ]

    # Why it has no electromigration check, its target's opt-out or that it
    # has no layout, exempts its children from `cooler`, as each child's
    # own exempts it.
    unchecked = info.no_electromigration_check or ("" if info.layout else "it has no layout")
    if unchecked:
        args.append("--no-electromigration-check=" + unchecked)
    passed = _child_arguments(info.children, pdk, lambda file: _rlocationpath(ctx, file), uses = True)
    out = _arguments_file(ctx, args + passed.args + _other_arguments(target))
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files + passed.files),
    )]

# The children test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see ic/ledare/children.py): the
# block's label, generator and parameters on the process, its spec and
# requirements there, if it has a spec, why it has no electromigration
# check, if it has none, and its children with their uses, from its
# LedareBlockInfo; and the label, declared generator and source modules of
# each other block that it depends on, which the `_depended_on` aspect
# gathers. With the files in its runfiles.
_children_arguments = rule(
    implementation = _children_arguments_impl,
    attrs = {
        # The block's `name` (`name_library` for a known post-layout
        # failure, or for a block without a spec).
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo], aspects = [_depended_on]),
        "pdk": attr.string(mandatory = True),
    },
)

def _children_test(name, block, pdk):
    """The children test of a block on `pdk`, `name`, and its arguments.

    A rule writes the test's arguments from the LedareBlockInfo of the
    block and of the blocks that it depends on. The test depends on the
    block, whose code imports the children's and theirs, and on the PDK's
    descriptor, from which it builds the schematic and the benches, which
    it doesn't simulate.

    Args:
      name: The test, `<block>_<pdk>_children`.
      block: The block's `name` (`name_library` for a known post-layout
        failure, or for a block without a spec).
      pdk: The process, one of the block's and every child's.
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
        visibility,
        spec = True,
        qualification_table = None):
    """Every check of a block, its sweep and its parameters library.

    Each is made from the block's target, `block`. Rules build each check's
    actions, and the library's module, from the block's LedareBlockInfo, and
    the layout's checks from the layout's LedareLayoutInfo, at analysis
    time, so the block's target is all that they need of it, in any
    package. What is chosen when BUILD files load is given here: the
    targets' names, the block's processes and whether it has a layout,
    which decide which targets exist, the tests' sizes, and the known
    failures, which tag tests "manual". See `ledare_block` for each target.

    Args:
      name: The targets' prefix, the block's name.
      block: The block's `name` (`name_library` for a known post-layout
        failure, or for a block without a spec), which returns its
        LedareBlockInfo.
      processes: The block's processes.
      layout: Whether the block has a layout generator, which decides
        whether the layout's targets, and those of the spec after it,
        exist. A block's BUILD file states it (`layout`); a variant in
        another package can't read it there, so a variant's states it of
        its block (`has_layout`), which the variant's parameters and
        requirements check against the block's LedareBlockInfo.
      golden: The golden file's path in the package.
      size: The size of the layout's golden test, as `ledare_block`'s
        `size` says.
      shard_count: The spec checks' shards, each an action.
      known_postlayout_failures: Dict from PDK name to why the block is
        known to fail its spec post-layout there.
      known_asymmetries: Dict from PDK name to why the block's layout is
        known to fail the symmetry test there.
      visibility: The parameters library's: the block's, or for a block
        that isn't finished, `name_library`'s.
      spec: Whether the block has a spec, without which it has no spec
        checks and no sweep.
      qualification_table: The path in the package of the block's
        qualification table, which its reports check, or None.
    """

    # Its parameters and requirements on each process, for the tests and
    # binaries that read them.
    _parameters_library(
        name = name + "_parameters",
        block = block,
        source = "//%s:%s" % (native.package_name(), name),
        visibility = visibility,
    )
    if qualification_table and not spec:
        fail("qualification_table: %s has no spec, whose reports the table would be of" % name)

    # The spec checks' reports, before and after layout on each process,
    # which the qualification table is of.
    reports = []
    for pdk in processes:
        # The block places other blocks' modules only at its children's
        # parameters, which it names in its LedareBlockInfo; see
        # ic/ledare/children.py.
        _children_test(
            name = name + "_" + pdk + "_children",
            block = block,
            pdk = pdk,
        )

        # The layout's action, which `_layout_targets` makes below, whose
        # cells the spec checks read, before layout too.
        drawn = ":" + name + "_" + pdk + "_layout" if layout else None
        if spec:
            reports.append(_spec_check(
                name = name + "_" + pdk,
                block = block,
                pdk = pdk,
                shard_count = shard_count,
                tags = [],
                layout = drawn,
            ))
        if not layout:
            continue
        _layout_targets(
            name = name + "_" + pdk,
            block = block,
            pdk = pdk,
            known_failure = known_postlayout_failures.get(pdk),
            spec = spec,
        )
        _layout_checks(
            name = name + "_" + pdk,
            block = block,
            pdk = pdk,
            known_asymmetry = pdk in known_asymmetries,
        )
        if spec:
            reports.append(_spec_check(
                name = name + "_" + pdk + "_postlayout",
                block = block,
                pdk = pdk,
                shard_count = shard_count,
                tags = ["manual"] if pdk in known_postlayout_failures else [],
                layout = drawn,
                extracted = name + "_" + pdk + "_extracted.spice",
                lvs = name + "_" + pdk + "_lvs_report.binarypb",
            ))

    # Golden hashes of what the layout generator draws from the parameters
    # on every PDK, which the layout actions drew; see "Changing what
    # layout code draws" in ic/ledare/docs/layout.md.
    if layout:
        _block_golden_test(
            name = name + "_layout_golden",
            block = block,
            prefix = name,
            processes = processes,
            golden = golden,
            size = size,
        )

    if qualification_table:
        # Its check reads the known post-layout failures' reports, so it is
        # manual too, as their tests are.
        _qualification_table(
            name,
            qualification_table,
            reports,
            tags = ["manual"] if known_postlayout_failures else [],
        )

    # Checks variants of the parameters against the spec, which a block
    # may lack; see ic/ledare/docs/sweeps.md. It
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

def _qualification_table(name, table, reports, tags):
    """A block's qualification table's test, and the binary that writes it.

    The test checks that the table is the datasheet of the block's reports.
    Both run ic/ledare/spec/qualification.py on `reports`, the labels of
    the block's spec checks' reports, so that `bazel run` of the binary
    builds them first, and neither reads a report that an earlier build
    left in `bazel-testlogs` or `bazel-bin` (decisions/specs.md,
    "Qualification tables"). The binary has the reports and not the table,
    which it writes without reading, so that it writes a block's first
    table: a missing file in its runfiles would fail it to build.

    Args:
      name: The block's name.
      table: The table's path in the package, e.g. "qualification.md".
      reports: The labels of the block's checks' reports.
      tags: The test's tags: "manual" for a block known to fail
        post-layout, whose post-layout tests are.
    """
    package = native.package_name()
    binary = name + "_qualification_table"
    args = [
        "--source=%s/%s" % (package, table),
        "--target=//%s:%s" % (package, binary),
    ] + ["$(rlocationpaths %s)" % report for report in reports]
    deps = ["//ic/ledare/spec:qualification"]
    py_test(
        name = binary + "_check",
        size = "small",
        main_module = "ic.ledare.spec.qualification",
        args = ["--table=$(rlocationpath %s)" % table] + args,
        data = [table] + reports,
        deps = deps,
        tags = tags,
    )
    py_binary(
        name = binary,
        testonly = True,
        main_module = "ic.ledare.spec.qualification",
        args = args,
        data = reports,
        deps = deps,
    )

# The rules that write the arguments of a golden test, a sweep, the
# electromigration test and the children test, the electromigration
# check's report, and that build a parent's or a variant's parameters and
# a variant's requirements, for Ledare's own analysis tests
# (ic/ledare/known_failure_test, ic/ledare/scheduling_test,
# ic/ledare/variant_test, ic/framework_tests), which make them on their
# own to test how they fail, a variant's parameters from its block's
# target alone, the electromigration test's arguments and report from a
# block's provider with shortfalls that no fixture has, or the children
# test's of
# a real parent whose children state lifetimes, which no fixture's do:
# made by the macros, a failing one would break every test that reads it,
# and a block's are private to its package. Blocks use the macros.
rules_for_tests = struct(
    block_parameters = _block_parameters,
    variant_requirements = _variant_requirements,
    golden_arguments = _golden_arguments,
    sweep_arguments = _sweep_arguments,
    electromigration_arguments = _electromigration_arguments,
    electromigration_report = _electromigration_report,
    children_arguments = _children_arguments,
)

def _explain_arguments_impl(ctx):
    info = ctx.attr.parameters[_ParametersInfo]
    out = _arguments_file(ctx, ["--layout=" + ctx.attr.layout] + [
        "--also=" + other
        for other in ctx.attr.also
    ] + [
        "--parameters-file=%s=%s" % (pdk, _rlocationpath(ctx, file))
        for pdk, file in info.files.items()
    ])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + info.files.values()),
    )]

# The explain binary's or test's arguments, a file of them, one a line,
# which it reads (`@` and its path in the runfiles): the layout generator,
# the test's other ones, and the parameter file on each process of a
# parameters library, which its runfiles have.
_explain_arguments = rule(
    implementation = _explain_arguments_impl,
    attrs = {
        # The other picture layouts, for the test, as `layout`.
        "also": attr.string_list(),
        # The picture's layout generator, "module:function" with the
        # module's dotted path.
        "layout": attr.string(mandatory = True),
        "parameters": attr.label(mandatory = True, providers = [_ParametersInfo]),
    },
)

def _layout_reference(package, layout):
    """`layout`, "module:function" in `package`, with the module's dotted path."""
    module, _, function = layout.partition(":")
    return _module(package, module) + ":" + function

def picture_explain(name, layout, parameters, deps = []):
    """A binary that explains a block's routing picture.

    It prints what each element of the picture expands to, and the rows'
    contacts, on the first process of `parameters`, then what the picture
    means differently on each of them; see ic/ledare/docs/pictures.md. Its
    test is a test of Ledare, which `picture_explain_test` declares in
    ic/framework_tests. A rule writes its arguments (`name_arguments`) from
    the library. It is testonly, as the library is; `bazel run` runs it.

    Args:
      name: the binary, `<block>_picture_explain` by convention.
      layout: the picture's layout generator, as "module:function" in this
        package. `bazel run :<name> -- --layout=<module.path:function>`
        explains another, and `-- --pdk=<pdk>` explains another process
        in full.
      parameters: the block's parameters library, e.g. ":ota_parameters",
        whose parameters it explains the picture at, which holds the
        block's code too.
      deps: further libraries that hold the layout generator.
    """
    _explain_arguments(
        name = name + "_arguments",
        testonly = True,
        layout = _layout_reference(native.package_name(), layout),
        parameters = parameters,
        visibility = ["//visibility:private"],
    )
    py_binary(
        name = name,
        testonly = True,
        main_module = "ic.ledare.layout.routing.pictures.explain",
        args = ["@$(rlocationpath :" + name + "_arguments)"],
        data = [":" + name + "_arguments"],
        deps = [parameters] + deps + ["//ic/ledare/layout/routing/pictures:explain"] + [
            "//ic/ledare/pdk:" + pdk + "_descriptor"
            for pdk in PDKS
        ],
    )

def picture_explain_test(name, layout, parameters, also = [], deps = []):
    """A test, for ic/framework_tests, that a block's pictures explain.

    The explain binary's main, run for each process of `parameters`, and
    for `layout` and each of `also`, prints every part of its explanation,
    with no claim that the contacts contradict and no statement of a
    technique that doesn't hold
    (ic/ledare/layout/routing/pictures/explain_check.py).

    Args:
      name: the test, `<block>_picture_explain_test` by convention.
      layout: the picture's layout generator, as "module:function" in the
        package of `parameters`, as for picture_explain.
      parameters: the block's parameters library, e.g.
        "//ic/blocks/ota:ota_parameters", whose package holds the layouts,
        and at whose parameters the test explains them.
      also: the block's other picture layouts, as `layout`.
      deps: further libraries that hold the layouts.
    """
    package = native.package_relative_label(parameters).package
    _explain_arguments(
        name = name + "_arguments",
        testonly = True,
        layout = _layout_reference(package, layout),
        also = [_layout_reference(package, other) for other in also],
        parameters = parameters,
        visibility = ["//visibility:private"],
    )
    py_test(
        name = name,
        size = "small",
        main_module = "ic.ledare.layout.routing.pictures.explain_check",
        args = ["@$(rlocationpath :" + name + "_arguments)"],
        data = [":" + name + "_arguments"],
        deps = [parameters] + deps + ["//ic/ledare/layout/routing/pictures:explain_check"] + [
            "//ic/ledare/pdk:" + pdk + "_descriptor"
            for pdk in PDKS
        ],
    )
