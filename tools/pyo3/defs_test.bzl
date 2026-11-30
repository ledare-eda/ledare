# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests of `pyo3_module` (defs.bzl) that analyse its targets in a
configuration of the test's own."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")

def _stubs_test_impl(ctx):
    env = analysistest.begin(ctx)
    stubs = analysistest.target_under_test(env)[DefaultInfo].files.to_list()
    asserts.equals(env, ["tools/pyo3/_fixture.pyi"], [f.short_path for f in stubs])
    return analysistest.end(env)

# The stubs in an optimized build, where the extension's transition to its
# own optimized configuration changes nothing, so that stubgen writes them
# where ty reads them: no second action may write them there.
opt_stubs_test = analysistest.make(
    _stubs_test_impl,
    config_settings = {"//command_line_option:compilation_mode": "opt"},
)

# The stubs in a fastbuild build, linked from the extension's optimized
# configuration.
stubs_test = analysistest.make(_stubs_test_impl)
