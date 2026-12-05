# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Analysis tests of `drc_check`'s command line and `drc_config`'s PDK files."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load(":defs.bzl", "DrcConfigInfo")

def _top_test_impl(ctx):
    env = analysistest.begin(ctx)
    actions = [action for action in analysistest.target_actions(env) if action.mnemonic == "DrcCheck"]
    asserts.equals(env, 1, len(actions))
    argv = actions[0].argv
    asserts.equals(env, ctx.attr.tops, [argv[at + 1] for at, arg in enumerate(argv) if arg == "--top"])
    return analysistest.end(env)

# The `--top`s of the target under test's run of the decks, `tops`.
top_test = analysistest.make(
    _top_test_impl,
    attrs = {"tops": attr.string_list()},
)

def _pdk_files_test_impl(ctx):
    env = analysistest.begin(ctx)
    config = analysistest.target_under_test(env)[DrcConfigInfo]
    prefix = (config.pdk_root + "/") if config.pdk_root and config.pdk_root != "." else ""
    actual = sorted([
        f.path[len(prefix):] if prefix and f.path.startswith(prefix) else f.path
        for f in config.pdk_files.to_list()
    ])
    for forbidden in ctx.attr.forbidden_basenames:
        for path in actual:
            asserts.false(
                env,
                path.endswith("/" + forbidden) or path == forbidden,
                "unexpected file %r in DrcConfigInfo.pdk_files" % path,
            )
    for required in ctx.attr.required_paths:
        asserts.true(
            env,
            required in actual,
            "missing %r in DrcConfigInfo.pdk_files (%s)" % (required, actual),
        )
    if ctx.attr.exact_paths:
        asserts.equals(env, sorted(ctx.attr.exact_paths), actual)
    if ctx.attr.allowed_extensions:
        for path in actual:
            if path == "PDK_ROOT":
                continue
            ok = False
            for ext in ctx.attr.allowed_extensions:
                if path.endswith(ext):
                    ok = True
            asserts.true(
                env,
                ok,
                "file %r does not have an allowed extension %s" % (path, ctx.attr.allowed_extensions),
            )
    return analysistest.end(env)

# The PDK files bundled into a `drc_config` target.
pdk_files_test = analysistest.make(
    _pdk_files_test_impl,
    attrs = {
        "allowed_extensions": attr.string_list(),
        "exact_paths": attr.string_list(),
        "forbidden_basenames": attr.string_list(),
        "required_paths": attr.string_list(),
    },
)
