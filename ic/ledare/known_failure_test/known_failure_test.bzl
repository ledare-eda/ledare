"""Analysis tests of what a known post-layout failure blocks."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")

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
