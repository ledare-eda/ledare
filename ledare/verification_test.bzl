# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of what a verification's `name` returns: LedareVerificationInfo."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("@rules_python//python:py_info.bzl", "PyInfo")
load("//ledare/spec:simulation.bzl", "spec_data_of")
load(":block_info.bzl", "LedareBlockInfo")
load(":internal.bzl", "INTERNAL")
load(":verification.bzl", "LedareVerificationInfo")

visibility(INTERNAL)

def _sources(target):
    return [file.short_path for file in target[PyInfo].transitive_sources.to_list()]

def _verification_info_test_impl(ctx):
    env = analysistest.begin(ctx)
    info = analysistest.target_under_test(env)[LedareVerificationInfo]

    # The gradients' module, from `process` as the BUILD file wrote it, the
    # library that it resolves to, and the compiled data file (if given).
    asserts.equals(env, ctx.attr.process_module or None, info.process, "the module of `process`, as its label names it")
    asserts.equals(
        env,
        ctx.attr.process_library or None,
        str(info.process_library.label) if info.process_library else None,
        "the library of `process`",
    )
    asserts.equals(
        env,
        ctx.attr.process_data or None,
        info.process_data.short_path if info.process_data else None,
        "the compiled gradients data of `process_data`",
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
# the module of its `process` as the BUILD file named it, its compiled
# `process_data`, and its two sets of Python apart.
verification_info_test = analysistest.make(
    _verification_info_test_impl,
    attrs = {
        # Short paths that the measurement types' libraries carry, and what
        # reads the spec doesn't.
        "measurement_sources": attr.string_list(),
        # Expected short path of `info.process_data`, or empty for None.
        "process_data": attr.string(),
        # The label of the library of `process`, as `str` gives it.
        "process_library": attr.string(),
        # The module of `process`, as the spec's checks are given it.
        "process_module": attr.string(),
        # Short paths that what reads the spec carries, and the measurement
        # types' libraries don't.
        "spec_sources": attr.string_list(),
    },
)

def _verification_failure_test_impl(ctx):
    env = analysistest.begin(ctx)
    asserts.expect_failure(env, ctx.attr.message)
    return analysistest.end(env)

# Tests that an invalid `ledare_verification` fails analysis with `message`.
verification_failure_test = analysistest.make(
    _verification_failure_test_impl,
    expect_failure = True,
    attrs = {
        "message": attr.string(mandatory = True),
    },
)

def _verification_process_data_impl(ctx):
    file = ctx.attr.verification[LedareVerificationInfo].process_data
    if file == None:
        fail("%s: %s has no `process_data`" % (ctx.label, ctx.attr.verification.label))
    return [DefaultInfo(files = depset([file]), runfiles = ctx.runfiles(files = [file]))]

# Exposes a verification's compiled `LedareVerificationInfo.process_data` file
# as a single-file output for tests that decode and check it.
verification_process_data = rule(
    implementation = _verification_process_data_impl,
    attrs = {
        "verification": attr.label(mandatory = True, providers = [LedareVerificationInfo]),
    },
)

def _block_process_data_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareBlockInfo]
    of_data = spec_data_of(info)
    asserts.equals(env, ctx.attr.process_module or None, info.process, "LedareBlockInfo.process")
    asserts.equals(
        env,
        ctx.attr.process_data or None,
        info.process_data.short_path if info.process_data else None,
        "LedareBlockInfo.process_data",
    )
    asserts.true(env, of_data != None, "%s has spec_data_of(info)" % target.label)
    if of_data:
        asserts.equals(env, info.process, of_data.process, "spec_data_of(info).process")
        asserts.equals(env, info.process_data, of_data.process_data, "spec_data_of(info).process_data")
    if info.process_data:
        runfiles = [file.short_path for file in target[DefaultInfo].default_runfiles.files.to_list()]
        asserts.false(env, info.process_data.short_path in runfiles, "%s's runfiles have %s" % (target.label, info.process_data.short_path))
    return analysistest.end(env)

# Tests that a block or variant carries `process` and `process_data` on
# `LedareBlockInfo` and `spec_data_of(info)`, without leaking `process_data`
# into the block's runfiles.
block_process_data_test = analysistest.make(
    _block_process_data_test_impl,
    attrs = {
        "process_data": attr.string(),
        "process_module": attr.string(),
    },
)
