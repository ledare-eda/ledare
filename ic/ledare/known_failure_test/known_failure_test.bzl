"""Analysis tests of what an unfinished block blocks, and the providers of
blocks that list shortfalls that no fixture has."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ic/ledare:block_info.bzl", "LedareBlockInfo")
load("//ic/ledare:users.bzl", "USERS")

visibility(USERS)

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
    fields["known_violations"] = {pdk: json.decode(checks) for pdk, checks in ctx.attr.known_violations.items()}
    fields["unchecked"] = {}
    children = dict(info.children)
    for field, listed in ctx.attr.children.items():
        child = _fields(children[field])
        child["known_violations"] = json.decode(listed)
        children[field] = struct(**child)
    fields["children"] = children
    return [LedareBlockInfo(**fields)]

# `block`'s LedareBlockInfo with `known_violations` (by process, as
# json.encode gives `ledare_block`'s) in place of its own, and nothing
# unchecked, and its children's with theirs: what a block whose wires fall
# short gives the rules that read it, for a test of the arguments that they
# write, without a block that falls short, whose test would need
# simulations of a DC state.
violations = rule(
    implementation = _violations_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # Dict from a field of the block's children to that child's
        # `known_violations`, as json.encode gives it, in place of its own.
        "children": attr.string_dict(),
        "known_violations": attr.string_dict(mandatory = True),
    },
)
