# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests for `ledare_pdk` validation wiring and `PdkInfo` propagation."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:pdk.bzl", "PdkInfo")

def _pdk_validation_wired_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    validations = [f.short_path for f in target[OutputGroupInfo]._validation.to_list()]
    asserts.true(
        env,
        ctx.attr.expected_validation in validations,
        "%s _validation (%s) should contain %s" % (
            target.label,
            validations,
            ctx.attr.expected_validation,
        ),
    )
    if ctx.attr.expected_arg:
        actions = [a for a in target.actions if a.mnemonic == "LedareValidatePdkName"]
        asserts.equals(env, 1, len(actions), "expected one LedareValidatePdkName action")
        asserts.true(
            env,
            ctx.attr.expected_arg in actions[0].argv,
            "LedareValidatePdkName argv %s should contain %s" % (
                actions[0].argv,
                ctx.attr.expected_arg,
            ),
        )
    return analysistest.end(env)

pdk_validation_wired_test = analysistest.make(
    _pdk_validation_wired_impl,
    attrs = {
        "expected_arg": attr.string(),
        "expected_validation": attr.string(mandatory = True),
    },
)

def _pdk_default_runfiles_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[PdkInfo]
    default_files = [f.short_path for f in target[DefaultInfo].files.to_list()]
    runfiles = [f.short_path for f in target[DefaultInfo].default_runfiles.files.to_list()]
    asserts.equals(
        env,
        [info.descriptor.short_path],
        default_files,
        "ledare_pdk DefaultInfo.files should contain only the descriptor",
    )
    asserts.equals(
        env,
        [info.descriptor.short_path],
        runfiles,
        "ledare_pdk DefaultInfo.default_runfiles should contain only the descriptor (never installed trees or models)",
    )
    return analysistest.end(env)

pdk_default_runfiles_test = analysistest.make(_pdk_default_runfiles_impl)
