# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of what the `pdk_names` aspect reads (pdk_names.bzl):
the targets whose own sources or commands an action of it reads, by the
files that the actions write, `<target>.pdk_names`, and the targets that
it refuses."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load(":pdk_names.bzl", "PDK_NAMES_SKIP", "pdk_names")

def _with_skip_tag(kwargs):
    tags = list(kwargs.get("tags", []))
    if PDK_NAMES_SKIP not in tags:
        tags.append(PDK_NAMES_SKIP)
    return dict(kwargs, tags = tags)

def _scanned_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    written = target[OutputGroupInfo].pdk_names.to_list()
    asserts.false(env, [file for file in written if file.is_source], "a source in the group")
    asserts.equals(
        env,
        sorted(ctx.attr.read),
        sorted([file.basename.removesuffix(".pdk_names") for file in written]),
    )
    return analysistest.end(env)

_pdk_names_scanned_test = analysistest.make(
    _scanned_impl,
    attrs = {"read": attr.string_list()},
    extra_target_under_test_aspects = [pdk_names],
)

def pdk_names_scanned_test(**kwargs):
    """Tests that `pdk_names` scans `read`'s targets and no others."""
    _pdk_names_scanned_test(**_with_skip_tag(kwargs))

_pdk_names_unset_test = analysistest.make(
    _scanned_impl,
    attrs = {"read": attr.string_list(default = [])},
    config_settings = {
        str(Label("//ledare/lint:pdk_descriptors")): str(Label("//ledare/lint:no_pdk_descriptors")),
    },
    extra_target_under_test_aspects = [pdk_names],
)

def pdk_names_unset_test(**kwargs):
    """Tests that `pdk_names` emits no actions when `pdk_descriptors` is unset."""
    _pdk_names_unset_test(**_with_skip_tag(kwargs))

_pdk_names_select_descriptors_test = analysistest.make(
    _scanned_impl,
    attrs = {"read": attr.string_list()},
    config_settings = {
        "//command_line_option:compilation_mode": "dbg",
        str(Label("//ledare/lint:pdk_descriptors")): str(Label("//pdks:pdk_descriptors_select_fixture")),
    },
    extra_target_under_test_aspects = [pdk_names],
)

def pdk_names_select_descriptors_test(**kwargs):
    """Tests that `pdk_names` resolves `//ledare/lint:pdk_descriptors` in target config."""
    _pdk_names_select_descriptors_test(**_with_skip_tag(kwargs))

def _refused_impl(ctx):
    env = analysistest.begin(ctx)
    asserts.expect_failure(env, ctx.attr.expected_message)
    return analysistest.end(env)

_pdk_names_refused_test = analysistest.make(
    _refused_impl,
    attrs = {
        "expected_message": attr.string(default = "has Python sources"),
    },
    expect_failure = True,
    extra_target_under_test_aspects = [pdk_names],
)

def pdk_names_refused_test(**kwargs):
    """Tests that `pdk_names` fails analysis on unsupported rule kinds with sources."""
    _pdk_names_refused_test(**_with_skip_tag(kwargs))

def _refused_pdk_dep_impl(ctx):
    env = analysistest.begin(ctx)
    asserts.expect_failure(env, "in a PDK package; only testonly targets of ledare may depend on a PDK package")
    return analysistest.end(env)

_pdk_names_refuses_pdk_dep_test = analysistest.make(
    _refused_pdk_dep_impl,
    expect_failure = True,
    extra_target_under_test_aspects = [pdk_names],
)

def pdk_names_refuses_pdk_dep_test(**kwargs):
    """Tests that `pdk_names` fails analysis on a direct or transitive PDK dep."""
    _pdk_names_refuses_pdk_dep_test(**_with_skip_tag(kwargs))

def _refused_toolbox_dep_impl(ctx):
    env = analysistest.begin(ctx)
    asserts.expect_failure(env, "in the toolbox; only testonly targets of ledare outside ledare/toolbox may depend on the toolbox")
    return analysistest.end(env)

_pdk_names_refuses_toolbox_dep_test = analysistest.make(
    _refused_toolbox_dep_impl,
    expect_failure = True,
    extra_target_under_test_aspects = [pdk_names],
)

def pdk_names_refuses_toolbox_dep_test(**kwargs):
    """Tests that `pdk_names` fails analysis on a direct or transitive toolbox dep."""
    _pdk_names_refuses_toolbox_dep_test(**_with_skip_tag(kwargs))

_pdk_names_refuses_toolbox_dep_unset_test = analysistest.make(
    _refused_toolbox_dep_impl,
    config_settings = {
        str(Label("//ledare/lint:pdk_descriptors")): str(Label("//ledare/lint:no_pdk_descriptors")),
    },
    expect_failure = True,
    extra_target_under_test_aspects = [pdk_names],
)

def pdk_names_refuses_toolbox_dep_unset_test(**kwargs):
    """Tests that `pdk_names` refuses a toolbox dep with `pdk_descriptors` unset too."""
    _pdk_names_refuses_toolbox_dep_unset_test(**_with_skip_tag(kwargs))

_pdk_names_refuses_toolbox_dep_as_descriptors_test = analysistest.make(
    _refused_toolbox_dep_impl,
    config_settings = {
        str(Label("//ledare/lint:pdk_descriptors")): str(Label("//ledare/lint:toolbox_dep_fixture_non_testonly")),
    },
    expect_failure = True,
    extra_target_under_test_aspects = [pdk_names],
)

def pdk_names_refuses_toolbox_dep_as_descriptors_test(**kwargs):
    """Tests that `pdk_names` refuses a toolbox dep of the target that `pdk_descriptors` selects."""
    _pdk_names_refuses_toolbox_dep_as_descriptors_test(**_with_skip_tag(kwargs))

# Minimal test rule (`test = True`) with `data`, used both with `testonly = False`
# (a rule whose kind ends in `_test` that production targets may depend on) and
# with default `testonly = True` (a repo-defined Starlark test rule that still
# propagates `pdk_names` through `data` onto a forbidden non-testonly dep).
def _repo_data_test_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(output = out, content = "#!/bin/sh\nexit 0\n", is_executable = True)
    return [DefaultInfo(executable = out)]

repo_data_test = rule(
    implementation = _repo_data_test_impl,
    test = True,
    attrs = {
        "data": attr.label_list(allow_files = True),
    },
)

# Minimal non-testonly rule named `sessions_solve`, used to verify that
# `pdk_names` does not skip targets by rule kind.
def _sessions_solve_impl(_ctx):
    return [DefaultInfo()]

sessions_solve = rule(
    implementation = _sessions_solve_impl,
    attrs = {
        "data": attr.label_list(allow_files = True),
    },
)
