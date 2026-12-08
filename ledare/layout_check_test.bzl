# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of a block's layout and what checks it, and of its sweep:
rules that read the block's LedareBlockInfo, and the layout's
LedareLayoutInfo."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare/layout:layout.bzl", "LedareExtractionInfo", "LedareLayoutInfo")
load(":internal.bzl", "INTERNAL")
load(":runfiles.bzl", "rlocationpath")

visibility(INTERNAL)

def _passes(argv, flag, path, joined = False):
    """The arguments of `argv` that pass the file at `path` as `flag`.

    `path` is a short path; an argument passes it by its path in the
    execution root, a source file's or one under bazel-out. With `joined`,
    `flag` is the argument's start before the path, its `=` and any prefix
    included.
    """
    lead = flag if joined else flag + "="
    return [
        argument
        for argument in argv
        if argument == lead + path or (argument.startswith(lead + "bazel-out/") and argument.endswith("/" + path))
    ]

def counted(entries):
    """Each entry of `entries` by the number of times that it is passed, in order.

    An entry that ends with `#<n>` is passed `n` times, as each stage's
    results of a pool, which one short path names in each stage's
    configuration (ledare/spec/simulation.bzl, `sessions_solve`); any other
    once.

    Args:
      entries: A list of strings.

    Returns:
      A dict from each entry, without its count, to its count.
    """
    found = {}
    for entry in entries:
        given, mark, count = entry.rpartition("#")
        if mark and count.isdigit():
            entry = given
        found[entry] = found.get(entry, 0) + (int(count) if mark and count.isdigit() else 1)
    return found

def _check_reference(env, label, action, entry):
    """Checks the layout reference that `action` passes, as `entry` states it.

    `entry` is "<flag>=<kind>:<field>=<value>;...", a diagram's or a
    script's reference (ledare.bzl, `_drawer_reference`). The one argument
    that passes it has the same fields in the same order, each value the
    same, but a short path of one of the action's inputs, which the argument
    names by the input's path, with or without its configuration's
    bazel-out prefix; or of a file that the action names but doesn't read,
    by its path in the output tree.

    Args:
      env: The analysis test's environment.
      label: The target under test's label, for the messages.
      action: The action that passes the reference.
      entry: The reference expected, with short paths for its files.
    """
    flag, _, reference = entry.partition("=")
    kind, _, fields = reference.partition(":")
    lead = flag + "=" + kind + ":"
    passed = [argument for argument in action.argv if argument.startswith(lead)]
    asserts.equals(env, 1, len(passed), "%s passes a %s reference as %s" % (label, kind, flag))
    if len(passed) != 1:
        return
    paths = {file.short_path: file.path for file in action.inputs.to_list()}
    expected = [field.partition("=") for field in fields.split(";")]
    found = [field.partition("=") for field in passed[0][len(lead):].split(";")]
    asserts.equals(env, [key for key, _, _ in expected], [key for key, _, _ in found], "%s's %s reference's fields" % (label, flag))
    for (key, _, value), (_, _, actual) in zip(expected, found):
        wanted = paths.get(value, value)

        # A file that the action names but doesn't read, as the matching
        # check's reference names the drawing program, which it never runs:
        # by its path in its configuration's output tree.
        if wanted == value and actual.startswith("bazel-out/") and actual.endswith("/" + value):
            wanted = actual
        asserts.equals(env, wanted, actual, "%s's %s reference's %s" % (label, flag, key))

def _layout_action_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = [action for action in analysistest.target_actions(env) if action.mnemonic == ctx.attr.mnemonic]
    asserts.equals(env, 1, len(actions), "%s has one %s action" % (target.label, ctx.attr.mnemonic))
    if len(actions) != 1:
        return analysistest.end(env)
    action = actions[0]
    asserts.true(
        env,
        action.argv[0].endswith("/" + ctx.attr.executable),
        "%s runs %s, not %s" % (target.label, ctx.attr.executable, action.argv[0]),
    )
    for argument in ctx.attr.arguments:
        asserts.true(env, argument in action.argv, "%s runs with %s" % (target.label, argument))
    for flag in ctx.attr.absent:
        passed = [argument for argument in action.argv if argument == flag or argument.startswith(flag + "=")]
        asserts.equals(env, [], passed, "%s runs without %s" % (target.label, flag))
    inputs = [file.short_path for file in action.inputs.to_list()]
    input_paths = [file.path for file in action.inputs.to_list()]
    outputs = [file.short_path for file in action.outputs.to_list()]
    for flag, path in ctx.attr.inputs.items():
        asserts.true(env, path in inputs, "%s reads %s" % (target.label, path))
        asserts.equals(env, 1, len(_passes(action.argv, flag, path)), "%s passes %s as %s" % (target.label, path, flag))
    for flag, dep in ctx.attr.input_targets.items():
        dep_files = dep[DefaultInfo].files.to_list()
        asserts.equals(env, 1, len(dep_files), "%s's %s input target %s has one file" % (target.label, flag, dep.label))
        if len(dep_files) == 1:
            expected_file = dep_files[0]
            asserts.true(env, expected_file.path in input_paths, "%s reads %s" % (target.label, expected_file.path))
            passed = [argument for argument in action.argv if argument == flag + "=" + expected_file.path]
            asserts.equals(env, 1, len(passed), "%s passes %s as %s" % (target.label, expected_file.path, flag))
    for entry, count in counted(ctx.attr.files).items():
        # "<flag>=<short path>", or "<flag>=<prefix>|<short path>", as
        # `--tested` passes a layout and its parameter file; or
        # "<flag>=<name>=|<short path>", as `--simulation-results` passes a
        # set's directory after its name, `<name>=`, without the bar; with
        # `#<n>`, passed `n` times (`counted`).
        flag, _, value = entry.partition("=")
        prefix, bar, path = value.rpartition("|")
        if prefix.endswith("="):
            bar = ""
        asserts.true(env, path in inputs, "%s reads %s" % (target.label, path))
        asserts.equals(env, count, len(_passes(action.argv, flag + "=" + prefix + bar, path, joined = True)), "%s passes %s %d times" % (target.label, entry, count))
    if ctx.attr.reference:
        _check_reference(env, target.label, action, ctx.attr.reference)

    # Each other block that it passes, with its generator file among its
    # inputs, by its path in the execution root.
    paths_of = {file.short_path: file.path for file in action.inputs.to_list()}
    passed_others = [argument for argument in action.argv if argument.startswith("--other=")]
    asserts.equals(env, len(ctx.attr.others), len(passed_others), "%s passes %d other blocks" % (target.label, len(ctx.attr.others)))
    for entry in ctx.attr.others:
        other, _, rest = entry.partition("|")
        path, _, modules = rest.partition("|")
        asserts.true(env, path in inputs, "%s reads %s" % (target.label, path))
        expected = "--other=%s|%s|%s" % (other, paths_of.get(path, path), modules)
        asserts.true(env, expected in passed_others, "%s passes %s" % (target.label, expected))
    for path in ctx.attr.unread:
        asserts.false(env, path in inputs, "%s doesn't read %s" % (target.label, path))
    for dep in ctx.attr.unread_targets:
        for forbidden in dep[DefaultInfo].files.to_list():
            asserts.false(env, forbidden.path in input_paths, "%s doesn't read %s" % (target.label, forbidden.path))
    for flag, path in ctx.attr.outputs.items():
        asserts.true(env, path in outputs, "%s writes %s" % (target.label, path))
        asserts.equals(env, 1, len(_passes(action.argv, flag, path)), "%s passes %s as %s" % (target.label, path, flag))
    asserts.equals(env, sorted(ctx.attr.outputs.values()), sorted(outputs))

    # The tools that it passes to the executable, which are among its inputs.
    for flag, tool in ctx.attr.tools.items():
        passed = [argument for argument in action.argv if argument.startswith(flag + "=") and argument.endswith("/" + tool)]
        asserts.equals(env, 1, len(passed), "%s passes %s as %s" % (target.label, tool, flag))
        for argument in passed:
            asserts.true(env, argument[len(flag) + 1:] in input_paths, "%s has %s among its inputs" % (target.label, tool))
    asserts.equals(env, ctx.attr.environment, action.env)

    # What the checks of a layout read of it, from the layout's target.
    if LedareLayoutInfo in target:
        info = target[LedareLayoutInfo]
        asserts.equals(env, ctx.attr.block, info.block)
        asserts.equals(env, ctx.attr.pdk, info.pdk)
        for field, flag in (("gds", "--gds"), ("cells", "--cells"), ("drawing", "--drawing"), ("drawn_circuit", "--drawn-circuit"), ("circuit", "--circuit")):
            # The drawing of a layout that a fixture's edit writes again
            # writes the cells and the Drawing that the edit reads, not the
            # layout's.
            if ctx.attr.edited and field in ("cells", "drawing"):
                continue

            # The layout's GDS is the fill action's, where `gds` names it.
            expected = ctx.attr.gds if field == "gds" and ctx.attr.gds else ctx.attr.outputs.get(flag)
            if expected:
                asserts.equals(env, expected, getattr(info, field).short_path)

    # And of an extraction: its netlist, and the layout that it is of.
    if LedareExtractionInfo in target:
        info = target[LedareExtractionInfo]
        asserts.equals(env, ctx.attr.outputs["--extraction"], info.extraction.short_path)
        if "--gds" in ctx.attr.input_targets:
            gds_files = ctx.attr.input_targets["--gds"][DefaultInfo].files.to_list()
            if len(gds_files) == 1:
                asserts.equals(env, gds_files[0].path, info.layout.gds.path)
        else:
            asserts.equals(env, ctx.attr.inputs["--gds"], info.layout.gds.short_path)
    return analysistest.end(env)

# Tests that `target_under_test`, a block's `name_<pdk>_layout`,
# `_lvs_report` or `_extraction`, a check's report action, or the action
# that builds parameters or requirements, runs one action of `mnemonic`, of
# `executable` (the end of its path) with `arguments` and without `absent`,
# reading `inputs` and writing `outputs`, each a dict from the flag that
# passes a file to its short path, and reading `files`, each
# "<flag>=<short path>" or "<flag>=<prefix>|<short path>", for a flag that
# passes several or one with a prefix, and `#<n>` after one passed `n`
# times (`counted`), and not reading `unread`, short
# paths, passing `tools`, a dict from the flag to the end of the tool's
# path, in `environment`; passing the layout reference that `reference` states, "<flag>=stick:<field>=<value>;..." with
# the short paths of the files that it names (`_check_reference`); and
# passing `others` and no other block, each
# "<target>|<short path of its generator file>|<modules>", reading the
# generator file. Of a
# layout, it also tests its LedareLayoutInfo:
# `block`, `pdk` and the files that `outputs` names, the GDS as `gds` names
# it where the fill action writes it, but for `edited`, the drawing of a
# fixture whose edit writes the layout's cells and Drawing again
# (`layout_edit`), none of those two; of an extraction,
# its LedareExtractionInfo: the netlist and the layout's GDS, as `outputs`
# and `inputs` (or `input_targets`) name them.
layout_action_test = analysistest.make(
    _layout_action_test_impl,
    attrs = {
        # Flags that it runs without, with or without a value.
        "absent": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        # The block's label and the process, as a layout's
        # LedareLayoutInfo has them.
        "block": attr.string(),
        # Whether the action is the drawing of a layout that a fixture's
        # edit writes again (`layout_edit`), whose cells and Drawing are
        # the edit's inputs.
        "edited": attr.bool(),
        "environment": attr.string_dict(mandatory = True),
        "executable": attr.string(mandatory = True),
        "files": attr.string_list(),
        # The layout's GDS, as LedareLayoutInfo has it, where another action
        # than this one writes it: the fill's, after the layout's.
        "gds": attr.string(),
        "input_targets": attr.string_keyed_label_dict(allow_files = True),
        "inputs": attr.string_dict(mandatory = True),
        "mnemonic": attr.string(mandatory = True),
        # Each other block that the block depends on, which it passes as
        # `--other`, "<target>|<short path of its generator file>|<modules>".
        "others": attr.string_list(),
        "outputs": attr.string_dict(mandatory = True),
        "pdk": attr.string(),
        # A layout reference that it passes, a diagram's or a script's,
        # with short paths for its files' paths.
        "reference": attr.string(),
        "tools": attr.string_dict(),
        # Short paths of files that it doesn't read.
        "unread": attr.string_list(),
        # Targets whose default files it doesn't read, checked by execution path.
        "unread_targets": attr.label_list(allow_files = True),
    },
)

def _named_files(flag, value):
    """The paths in the runfiles that an argument's value names.

    A child's are its generator file's and its parameters' (`--child`,
    `<field>|<target>|<generator file>|<parameters>`), and another block's
    its generator file's (`--other`, `<target>|<generator file>|<modules>`).
    Else it is the value, or its end after `<pdk>=` (`--parameters-file` of
    a golden test or a sweep) or the last `|`, which `--child-use` leaves
    empty for a child that states no lifetime, so that it names none.
    """
    parts = value.split("|")
    if flag == "--child" and len(parts) == 4:
        return parts[2:]
    if flag == "--other" and len(parts) == 3:
        return [parts[1]]
    found = value.rpartition("|")[2].rpartition("=")[2]
    return [found] if found else []

def _check_arguments_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    writes = [action for action in analysistest.target_actions(env) if action.mnemonic == "FileWrite"]
    asserts.equals(env, 1, len(writes))
    arguments = [ctx.expand_location(argument, ctx.attr.data) for argument in ctx.attr.arguments] if ctx.attr.data else ctx.attr.arguments
    actual = writes[0].content.splitlines()
    if ctx.attr.entries:
        global_lines = []
        sections = {}
        current = None
        for line in actual:
            if line.startswith("--entry="):
                current = line[len("--entry="):]
                asserts.false(env, current in sections, "%s repeats --entry=%s" % (target.label, current))
                sections[current] = [line]
            elif current == None:
                global_lines.append(line)
            else:
                sections[current].append(line)
        if ctx.attr.global_arguments:
            expected_global = [ctx.expand_location(argument, ctx.attr.data) for argument in ctx.attr.global_arguments] if ctx.attr.data else ctx.attr.global_arguments
            asserts.equals(env, expected_global, global_lines)
        selected = []
        for key in ctx.attr.entries:
            asserts.true(env, key in sections, "%s has --entry=%s (got %s)" % (target.label, key, sorted(sections)))
            selected.extend(sections.get(key, []))
        asserts.equals(env, arguments, selected)
        checked_args = (global_lines if ctx.attr.global_arguments else []) + arguments
    else:
        asserts.equals(env, arguments, actual)
        checked_args = arguments

    # The test gets every file that its arguments name.
    runfiles = {rlocationpath(ctx, file): True for file in target[DefaultInfo].default_runfiles.files.to_list()}
    for argument in checked_args:
        flag, _, value = argument.partition("=")
        if flag in ctx.attr.files:
            for path in _named_files(flag, value):
                asserts.true(env, path in runfiles, "%s's runfiles have %s" % (target.label, path))
    return analysistest.end(env)

# Tests that `target_under_test`, the `<check>_arguments` of a check of a
# layout (sign-off, LVS, symmetry, matching, the golden) or of a sweep, writes
# `arguments`, one a line, and has the files that its arguments of `files`,
# flags, name in its runfiles. When `entries` is non-empty, checks the
# `--entry=<key>` sections named in `entries` (and `global_arguments`, when
# non-empty, against the lines before the first `--entry=`).
check_arguments_test = analysistest.make(
    _check_arguments_test_impl,
    attrs = {
        "arguments": attr.string_list(mandatory = True),
        "data": attr.label_list(allow_files = True),
        "entries": attr.string_list(),
        "files": attr.string_list(mandatory = True),
        "global_arguments": attr.string_list(),
    },
)

def _gds_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    asserts.equals(env, [ctx.attr.gds], [file.short_path for file in target[DefaultInfo].files.to_list()])
    asserts.equals(env, [ctx.attr.gds], [file.short_path for file in target[DefaultInfo].data_runfiles.files.to_list()])
    asserts.equals(env, [], target[DefaultInfo].default_runfiles.files.to_list())
    if ctx.attr.validations:
        has_validation = OutputGroupInfo in target and hasattr(target[OutputGroupInfo], "_validation")
        asserts.true(env, has_validation, "%s has _validation output group" % target.label)
        if has_validation:
            actual = [file.short_path for file in target[OutputGroupInfo]._validation.to_list()]
            for expected in ctx.attr.validations:
                asserts.true(env, expected in actual, "%s's _validation contains %s (got %s)" % (target.label, expected, actual))
    return analysistest.end(env)

# Tests that `target_under_test`, a block's `name_<pdk>_gds`, gives `gds`,
# a short path, its only file, also in the runfiles of what has it in its
# `data`, but not in its default runfiles, as a filegroup has them.
gds_test = analysistest.make(
    _gds_test_impl,
    attrs = {
        "gds": attr.string(mandatory = True),
        # Short paths expected in OutputGroupInfo._validation when set.
        "validations": attr.string_list(),
    },
)
