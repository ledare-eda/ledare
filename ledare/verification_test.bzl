# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of what a verification's `name` returns: LedareVerificationInfo."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("@rules_python//python:py_info.bzl", "PyInfo")
load(":internal.bzl", "INTERNAL")
load(":verification.bzl", "LedareVerificationInfo")

visibility(INTERNAL)

def _sources(target):
    return [file.short_path for file in target[PyInfo].transitive_sources.to_list()]

def _verification_info_test_impl(ctx):
    env = analysistest.begin(ctx)
    info = analysistest.target_under_test(env)[LedareVerificationInfo]

    # The gradients' module, from `process` as the BUILD file wrote it, and
    # the library that it resolves to.
    asserts.equals(env, ctx.attr.process_module or None, info.process, "the module of `process`, as its label names it")
    asserts.equals(
        env,
        ctx.attr.process_library or None,
        str(info.process_library.label) if info.process_library else None,
        "the library of `process`",
    )

    # Its two sets of Python, apart: what reads the spec gets no
    # measurement's code, and the measurement types' no spec's class.
    spec = _sources(info.spec_libraries)
    measurements = _sources(info.measurement_types)
    for found in ctx.attr.spec_sources:
        asserts.true(env, found in spec, "what reads the spec imports %s" % found)
        asserts.false(env, found in measurements, "the measurement types carry %s" % found)
    for found in ctx.attr.measurement_sources:
        asserts.true(env, found in measurements, "the measurement types import %s" % found)
        asserts.false(env, found in spec, "what reads the spec carries %s" % found)
    return analysistest.end(env)

# Tests that `target_under_test`, a `ledare_verification`'s `name`, gives
# the module of its `process` as the BUILD file named it, and its two sets
# of Python apart.
verification_info_test = analysistest.make(
    _verification_info_test_impl,
    attrs = {
        # Short paths that the measurement types' libraries carry, and what
        # reads the spec doesn't.
        "measurement_sources": attr.string_list(),
        # The label of the library of `process`, as `str` gives it.
        "process_library": attr.string(),
        # The module of `process`, as the spec's checks are given it.
        "process_module": attr.string(),
        # Short paths that what reads the spec carries, and the measurement
        # types' libraries don't.
        "spec_sources": attr.string_list(),
    },
)
