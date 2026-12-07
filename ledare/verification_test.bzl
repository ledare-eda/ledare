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

    # The compiled gradients data of `process` (if given).
    asserts.equals(
        env,
        ctx.attr.process or None,
        info.process.short_path if info.process else None,
        "the compiled gradients data of `process`",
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
# its compiled `process` data and its two sets of Python apart.
verification_info_test = analysistest.make(
    _verification_info_test_impl,
    attrs = {
        # Short paths that the measurement types' libraries carry, and what
        # reads the spec doesn't.
        "measurement_sources": attr.string_list(),
        # Expected short path of `info.process`, or empty for None.
        "process": attr.string(),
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
    file = ctx.attr.verification[LedareVerificationInfo].process
    if file == None:
        fail("%s: %s has no `process`" % (ctx.label, ctx.attr.verification.label))
    return [DefaultInfo(files = depset([file]), runfiles = ctx.runfiles(files = [file]))]

# Exposes a verification's compiled `LedareVerificationInfo.process` file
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
    asserts.equals(
        env,
        ctx.attr.process or None,
        info.process.short_path if info.process else None,
        "LedareBlockInfo.process",
    )
    asserts.true(env, of_data != None, "%s has spec_data_of(info)" % target.label)
    if of_data:
        asserts.equals(env, info.process, of_data.process, "spec_data_of(info).process")
    if info.process:
        runfiles = [file.short_path for file in target[DefaultInfo].default_runfiles.files.to_list()]
        asserts.false(env, info.process.short_path in runfiles, "%s's runfiles have %s" % (target.label, info.process.short_path))
    return analysistest.end(env)

# Tests that a block or variant carries `process` on `LedareBlockInfo` and
# `spec_data_of(info)`, without leaking it into the block's runfiles.
block_process_data_test = analysistest.make(
    _block_process_data_test_impl,
    attrs = {
        "process": attr.string(),
    },
)
