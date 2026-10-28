"""Analysis tests of what a known post-layout failure blocks."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ic/ledare:block_info.bzl", "LedareBlockInfo")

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

def _overcurrents_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    fields = {field: getattr(info, field) for field in dir(info) if field not in ("to_json", "to_proto")}
    fields["known_overcurrents"] = {pdk: json.decode(nets) for pdk, nets in ctx.attr.known_overcurrents.items()}
    fields["no_electromigration_check"] = None
    return [LedareBlockInfo(**fields)]

# `block`'s LedareBlockInfo with `known_overcurrents` (by process, as
# json.encode gives `ledare_block`'s) in place of its own, and no opt-out:
# what a block whose wires fall short gives the rules that read it, for a
# test of the arguments that they write, without a block that falls short,
# whose test would need simulations of a DC state.
overcurrents = rule(
    implementation = _overcurrents_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "known_overcurrents": attr.string_dict(mandatory = True),
    },
)
