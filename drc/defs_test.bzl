# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Analysis tests of `drc_check`'s command line: the top that a caller names
passed as given, "" too, and none where it names none."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")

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
