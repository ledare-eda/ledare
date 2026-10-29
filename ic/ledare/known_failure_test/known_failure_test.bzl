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

def _fields(value):
    """A struct's or a provider's fields, by name."""
    return {field: getattr(value, field) for field in dir(value) if field not in ("to_json", "to_proto")}

def _overcurrents_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    fields = _fields(info)
    fields["known_overcurrents"] = {pdk: json.decode(nets) for pdk, nets in ctx.attr.known_overcurrents.items()}
    fields["no_electromigration_check"] = None
    children = {}
    for field, child in info.children.items():
        listed = json.decode(ctx.attr.children.get(field, "{}"))
        children[field] = struct(**(_fields(child) | ({"known_overcurrents": listed} if listed else {})))
    fields["children"] = children
    return [LedareBlockInfo(**fields)]

# `block`'s LedareBlockInfo with `known_overcurrents` (by process, as
# json.encode gives `ledare_block`'s) in place of its own, and no opt-out,
# and with its children's `known_overcurrents` that `children` gives (by the
# parent's field, each as json.encode gives a dict from process to nets) in
# place of theirs: what a block whose wires fall short gives the rules that
# read it, for a test of the arguments that they write, without a block that
# falls short, whose test would need simulations of a DC state.
overcurrents = rule(
    implementation = _overcurrents_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "children": attr.string_dict(),
        "known_overcurrents": attr.string_dict(mandatory = True),
    },
)
