# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of what the `pdk_names` aspect reads (pdk_names.bzl):
the targets whose own sources or commands an action of it reads, by the
files that the actions write, `<target>.pdk_names`, and the targets that
it refuses."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load(":pdk_names.bzl", "pdk_names")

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

# Tests that the aspect reads the own sources/commands of `read`'s targets,
# and no other's, of `target_under_test` and its dependencies.
pdk_names_scanned_test = analysistest.make(
    _scanned_impl,
    attrs = {"read": attr.string_list()},
    extra_target_under_test_aspects = [pdk_names],
)

# Tests that the aspect emits no actions when `//ledare/lint:pdk_descriptors`
# is left at its empty default (`//ledare/lint:no_pdk_descriptors`).
pdk_names_unset_test = analysistest.make(
    _scanned_impl,
    attrs = {"read": attr.string_list(default = [])},
    config_settings = {
        str(Label("//ledare/lint:pdk_descriptors")): str(Label("//ledare/lint:no_pdk_descriptors")),
    },
    extra_target_under_test_aspects = [pdk_names],
)

def _refused_impl(ctx):
    env = analysistest.begin(ctx)
    asserts.expect_failure(env, ctx.attr.expected_message)
    return analysistest.end(env)

# Tests that the aspect fails the analysis of `target_under_test`, a rule
# of another kind than it reads with scanned-language sources.
pdk_names_refused_test = analysistest.make(
    _refused_impl,
    attrs = {
        "expected_message": attr.string(default = "has Python sources"),
    },
    expect_failure = True,
    extra_target_under_test_aspects = [pdk_names],
)

def _refused_pdk_dep_impl(ctx):
    env = analysistest.begin(ctx)
    asserts.expect_failure(env, "in a PDK package; only testonly targets of ledare may depend on a PDK package")
    return analysistest.end(env)

# Tests that the aspect fails the analysis of a non-testonly ledare target that
# depends (directly or transitively) on a target under //pdks/....
pdk_names_refuses_pdk_dep_test = analysistest.make(
    _refused_pdk_dep_impl,
    expect_failure = True,
    extra_target_under_test_aspects = [pdk_names],
)
