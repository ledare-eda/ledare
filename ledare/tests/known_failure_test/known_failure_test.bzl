# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of what an unfinished block blocks, and the providers of
blocks that list shortfalls that no fixture has."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:block_info.bzl", "LedareBlockInfo")
load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)

def _fails_to_build_impl(ctx):
    env = analysistest.begin(ctx)
    asserts.expect_failure(env, ctx.attr.message)
    return analysistest.end(env)

# Tests that `target_under_test` fails to build with an error containing
# `message`.
fails_to_build_test = analysistest.make(
    _fails_to_build_impl,
    expect_failure = True,
    attrs = {"message": attr.string(mandatory = True)},
)

def _fields(value):
    """The fields of a struct or a provider, as a dict."""
    return {field: getattr(value, field) for field in dir(value) if field not in ("to_json", "to_proto")}

def _violations_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    fields = _fields(info)
    children = dict(info.children)
    for field, child_target in ctx.attr.children.items():
        override = child_target[LedareBlockInfo]
        child = _fields(children[field])
        child_info = _fields(child["info"])
        child_info["exceptions"] = override.exceptions
        child_info["electromigration_opt_out"] = override.electromigration_opt_out
        child["info"] = LedareBlockInfo(**child_info)
        children[field] = struct(**child)
    fields["children"] = children
    return [LedareBlockInfo(**fields)]

# `block`'s LedareBlockInfo with its children's extracted exceptions replaced
# by those of the LedareBlockInfo targets in `children`: what a parent whose
# children list shortfalls gives the rules that read it, for a test of the
# arguments that they write, without a fixture that falls short.
violations = rule(
    implementation = _violations_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # Dict from a field of the block's children to a target whose
        # LedareBlockInfo supplies that child's extracted exceptions.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
    },
)
