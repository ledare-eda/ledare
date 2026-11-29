# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of what the `quantity_dimensions` aspect reaches
(quantity_dimensions.bzl): the proto_libraries whose descriptor sets its
actions read, by the files that they write,
`<proto_library>.quantity_dimensions`."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load(":quantity_dimensions.bzl", "quantity_dimensions")

def _reached_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    written = [
        file.basename.removesuffix(".quantity_dimensions")
        for file in target[OutputGroupInfo].quantity_dimensions.to_list()
    ]
    for name in ctx.attr.reached:
        asserts.true(env, name in written, "%s not among %s" % (name, written))
    return analysistest.end(env)

# Tests that the aspect, on `target_under_test`, checks the proto_libraries
# that `reached` names.
quantity_dimensions_reached_test = analysistest.make(
    _reached_impl,
    attrs = {"reached": attr.string_list()},
    extra_target_under_test_aspects = [quantity_dimensions],
)
