# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of what a pool with `pex_overrides` runs."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:block_info.bzl", "LedareBlockInfo", "LedareBlockUnderTestFilesInfo")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:spec_check_test.bzl", "all_actions", "pool_actions")

visibility(INTERNAL)

def _fields(value):
    return {field: getattr(value, field) for field in dir(value) if field not in ("to_json", "to_proto")}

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
    block_fields["pex_overrides"] = {str(ext_label): ctx.attr.level}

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
        "level": attr.string(default = "full"),
    },
)

def _pool_steps_test_impl(ctx):
    env = analysistest.begin(ctx)
    prefix = ctx.attr.pool + "/"
    steps = []
    for action in all_actions(env):
        if action.mnemonic not in _STEPS:
            continue
        outputs = [file.short_path.removeprefix(prefix) for file in action.outputs.to_list()]
        steps.append("%s: %s" % (action.mnemonic, " ".join(outputs)))
        for flag in ("--child=", "--below=", "--level="):
            for argument in action.argv:
                if argument.startswith(flag):
                    # A file by its path from the repository's root.
                    head, bar, path = argument.rpartition("|")
                    steps.append("  " + (head + bar + path.partition("/bin/")[2].removeprefix(prefix) if bar else argument))
    asserts.equals(env, ctx.attr.steps, steps)
    return analysistest.end(env)

_STEPS = ("LedareBlockUnderTest", "LedareSplice", "LedareRunnerBreaks", "LedareReduce")

# Tests that the pool `target_under_test`, `pool` its path from the
# repository's root, makes its block under test by `steps`: each action's
# mnemonic and outputs, under the pool's directory, and what it is given of
# children and levels.
pool_steps_test = analysistest.make(
    _pool_steps_test_impl,
    extra_target_under_test_aspects = [pool_actions],
    attrs = {
        "pool": attr.string(mandatory = True),
        "steps": attr.string_list(mandatory = True),
    },
)

# Each a variant whose `pex_overrides` can't be, and what it says.
REFUSED = {
    "inside": struct(
        block = ":chain_parent",
        message = "names //ledare/tests/chain_fixture:stage, which is only inside blocks whose extraction it states",
        pex_overrides = {
            "//ledare/tests/chain_fixture:chain": "full",
            "//ledare/tests/chain_fixture:stage": "full",
        },
    ),
    "no_layout": struct(
        block = ":parent_unlaid_child",
        message = "states \"full\" for //ledare/tests/variant_test:sized_undrawn, which has no layout to extract",
        pex_overrides = {"//ledare/tests/variant_test:sized_undrawn": "full"},
    ),
    "not_placed": struct(
        block = ":parent",
        message = "names //ledare/tests/chain_fixture:stage, which it doesn't place: the blocks below it are //ledare/tests/variant_test:sized",
        pex_overrides = {"//ledare/tests/chain_fixture:stage": "full"},
    ),
}
