# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests for `ledare_pdk` validation wiring and `PdkInfo` propagation."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:pdk.bzl", "PdkInfo")

def _pdk_validation_wired_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    has_path = bool(ctx.attr.expected_validation)
    has_target = ctx.attr.expected_validation_from != None
    asserts.true(
        env,
        has_path != has_target,
        "set exactly one of expected_validation or expected_validation_from",
    )
    if has_target:
        expected = [f.path for f in ctx.attr.expected_validation_from[OutputGroupInfo]._validation.to_list()]
        actual = [f.path for f in target[OutputGroupInfo]._validation.to_list()]
        asserts.true(
            env,
            len(expected) > 0,
            "%s should have _validation outputs" % ctx.attr.expected_validation_from.label,
        )
        for path in expected:
            asserts.true(
                env,
                path in actual,
                "%s _validation (%s) should contain %s" % (target.label, actual, path),
            )
    elif has_path:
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
        "expected_validation": attr.string(),
        "expected_validation_from": attr.label(),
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

def _pdk_render_runfiles_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = ctx.attr.pdk[PdkInfo]
    runfiles = {f.short_path: True for f in target[DefaultInfo].default_runfiles.files.to_list()}
    for required in [info.runfiles_manifest, info.descriptor, info.layer_properties_file]:
        if required != None:
            asserts.true(
                env,
                required.short_path in runfiles,
                "ledare_pdk_render runfiles should contain %s" % required.short_path,
            )
    forbidden = []
    for f in [
        info.signoff,
        info.cell_devices,
        info.model_bins,
        info.root,
        info.models,
        info.mismatch_models,
    ]:
        if f != None:
            forbidden.append(f)
    for entries in (info.estimate_read_files, info.stress_coefficients):
        for _, f in sorted(entries.items()):
            forbidden.append(f)
    for group in info.installed:
        for f in group.files.to_list():
            forbidden.append(f)
    for f in forbidden:
        asserts.false(
            env,
            f.short_path in runfiles,
            "ledare_pdk_render runfiles must not carry %s" % f.short_path,
        )
    return analysistest.end(env)

pdk_render_runfiles_test = analysistest.make(
    _pdk_render_runfiles_impl,
    attrs = {
        "pdk": attr.label(
            mandatory = True,
            providers = [PdkInfo],
        ),
    },
)

def _pdk_list_provider_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[PdkInfo]
    actual_checks = [c.key for c in info.checks]
    actual_pools = [p.kind for p in info.pools]
    asserts.equals(
        env,
        ctx.attr.expected_checks,
        actual_checks,
        "PdkInfo.checks keys should preserve declaration order",
    )
    asserts.equals(
        env,
        ctx.attr.expected_pools,
        actual_pools,
        "PdkInfo.pools kinds should preserve declaration order",
    )
    list_outputs = target[OutputGroupInfo].list.to_list()
    asserts.equals(
        env,
        [info.list.short_path],
        [f.short_path for f in list_outputs],
        "OutputGroupInfo.list should expose PdkInfo.list",
    )
    asserts.equals(
        env,
        [info.descriptor.short_path],
        [f.short_path for f in target[DefaultInfo].files.to_list()],
        "DefaultInfo.files should remain descriptor-only when checks and pools are set",
    )
    return analysistest.end(env)

pdk_list_provider_test = analysistest.make(
    _pdk_list_provider_impl,
    attrs = {
        "expected_checks": attr.string_list(mandatory = True),
        "expected_pools": attr.string_list(mandatory = True),
    },
)
