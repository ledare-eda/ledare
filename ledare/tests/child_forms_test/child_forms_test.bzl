# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests for `child_forms` pool splice actions."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:block_info.bzl", "LedareBlockInfo", "LedareBlockUnderTestFilesInfo")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:spec_check_test.bzl", "all_actions", "pool_actions")

visibility(INTERNAL)

def _fields(value):
    return {field: getattr(value, field) for field in dir(value) if field not in ("to_json", "to_proto")}

def _without_spec_impl(ctx):
    fields = _fields(ctx.attr.block[LedareBlockInfo])
    fields["spec"] = None
    fields["spec_data"] = None
    fields["spec_file"] = None
    return [LedareBlockInfo(**fields)]

# Clones `block`'s `LedareBlockInfo` with `spec = None` so a `manual_variant`
# refusal test can override a child with a laid-out, spec-less block of the
# same generator without declaring an extra laid-out fixture.
without_spec = rule(
    implementation = _without_spec_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
    },
)

def _with_fake_layout_impl(ctx):
    fields = _fields(ctx.attr.block[LedareBlockInfo])
    fields["layout"] = ctx.attr.layout_path
    return [LedareBlockInfo(**fields)]

# Clones `block`'s `LedareBlockInfo` with a non-empty `layout` path so a
# `manual_variant(layout = True)` refusal test can exercise laid-out variant
# refusals on form-carrying children without declaring an extra `.stk` layout.
with_fake_layout = rule(
    implementation = _with_fake_layout_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "layout_path": attr.string(default = "grandparent.stk"),
    },
)

def _with_external_child_label_impl(ctx):
    """Clones a parent's providers with one child's label rewritten to an external repo."""
    ext_label = Label(ctx.attr.child_label)
    block_fields = _fields(ctx.attr.block[LedareBlockInfo])
    children = dict(block_fields["children"])
    child = _fields(children[ctx.attr.field])
    child_info = _fields(child["info"])
    child_info["label"] = ext_label
    child["info"] = LedareBlockInfo(**child_info)
    children[ctx.attr.field] = struct(**child)
    block_fields["children"] = children

    files_fields = _fields(ctx.attr.files[LedareBlockUnderTestFilesInfo])
    child_files = dict(files_fields["children"])
    entry = _fields(child_files[ctx.attr.field])
    entry["label"] = ext_label
    child_files[ctx.attr.field] = LedareBlockUnderTestFilesInfo(**entry)
    files_fields["children"] = child_files
    return [
        LedareBlockInfo(**block_fields),
        LedareBlockUnderTestFilesInfo(**files_fields),
    ]

with_external_child_label = rule(
    implementation = _with_external_child_label_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "child_label": attr.string(mandatory = True),
        "field": attr.string(mandatory = True),
        "files": attr.label(mandatory = True, providers = [LedareBlockUnderTestFilesInfo]),
    },
)

def _splice_action_test_impl(ctx):
    env = analysistest.begin(ctx)
    actions = all_actions(env)
    but_actions = [a for a in actions if a.mnemonic == "LedareBlockUnderTest"]
    splice_actions = [a for a in actions if a.mnemonic == "LedareSplice"]
    asserts.equals(env, 1, len(but_actions), "expected one LedareBlockUnderTest action")
    if ctx.attr.expect_splice:
        asserts.equals(env, 1, len(splice_actions), "expected one LedareSplice action")
        if splice_actions:
            splice = splice_actions[0]
            asserts.equals(
                env,
                [ctx.attr.expected_output],
                [f.short_path for f in splice.outputs.to_list()],
            )
            for snippet in ctx.attr.expected_args:
                asserts.true(
                    env,
                    any([snippet in arg for arg in splice.argv]),
                    "expected LedareSplice argv to contain %r, got %r" % (snippet, splice.argv),
                )
        if but_actions:
            asserts.equals(
                env,
                [ctx.attr.expected_raw_output],
                [f.short_path for f in but_actions[0].outputs.to_list()],
            )
    else:
        asserts.equals(env, 0, len(splice_actions), "expected no LedareSplice action")
        if but_actions:
            asserts.equals(
                env,
                [ctx.attr.expected_output],
                [f.short_path for f in but_actions[0].outputs.to_list()],
            )
    return analysistest.end(env)

splice_action_test = analysistest.make(
    _splice_action_test_impl,
    extra_target_under_test_aspects = [pool_actions],
    attrs = {
        "expect_splice": attr.bool(mandatory = True),
        "expected_args": attr.string_list(),
        "expected_output": attr.string(mandatory = True),
        "expected_raw_output": attr.string(),
    },
)
