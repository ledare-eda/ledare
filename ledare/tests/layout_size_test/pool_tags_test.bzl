# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis test checking whether a simulation pool carries a tag."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")

_TargetTagsInfo = provider(
    doc = "Rule tags observed by an aspect for analysis-time tag assertions.",
    fields = {"tags": "List of tag strings on the inspected target."},
)

def _target_tags_aspect_impl(_target, ctx):
    return [_TargetTagsInfo(tags = list(ctx.rule.attr.tags))]

_target_tags_aspect = aspect(implementation = _target_tags_aspect_impl)

def _pool_tag_test_impl(ctx):
    env = analysistest.begin(ctx)
    tags = ctx.attr.checked_target[_TargetTagsInfo].tags
    tag = ctx.attr.tag
    if ctx.attr.expected:
        asserts.true(
            env,
            tag in tags,
            "%s tags %r must contain %r" % (ctx.attr.checked_target.label, tags, tag),
        )
    else:
        asserts.false(
            env,
            tag in tags,
            "%s tags %r must not contain %r" % (ctx.attr.checked_target.label, tags, tag),
        )
    return analysistest.end(env)

pool_tag_test = analysistest.make(
    _pool_tag_test_impl,
    attrs = {
        "checked_target": attr.label(
            aspects = [_target_tags_aspect],
            mandatory = True,
        ),
        "expected": attr.bool(default = True),
        "tag": attr.string(mandatory = True),
    },
)
