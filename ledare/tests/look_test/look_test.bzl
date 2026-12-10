# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An analysis test of a look's check: that a look in a package of its own
reaches a block's pool that is private to the block's package, through the
label that `ledare_look`, defined in //ledare, derives (ledare/look.bzl)."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)

_PoolsInfo = provider(
    doc = "The pools that a look's check names, as an aspect reads them.",
    fields = {"pools": "Each pool's label, by its attribute's name."},
)

def _pools_aspect_impl(_target, ctx):
    pools = {}
    for attribute in ["spec_pool", "postlayout_pool", "electromigration_pool"]:
        found = getattr(ctx.rule.attr, attribute, None)
        if found:
            pools[attribute] = found.label
    return [_PoolsInfo(pools = pools)]

_pools_aspect = aspect(implementation = _pools_aspect_impl)

def _reaches_impl(ctx):
    env = analysistest.begin(ctx)
    pools = ctx.attr.checked[_PoolsInfo].pools
    asserts.equals(
        env,
        {name: Label(label) for name, label in ctx.attr.pools.items()},
        pools,
        "%s names the block's pools" % ctx.attr.checked.label,
    )
    return analysistest.end(env)

# Tests that `checked`, a look's `<name>_check`, analyses, its block's pools
# `pools` among its dependencies, by their attributes' names, though they are
# private to the block's package.
look_reaches_test = analysistest.make(
    _reaches_impl,
    attrs = {
        "checked": attr.label(aspects = [_pools_aspect], mandatory = True),
        "pools": attr.string_dict(mandatory = True),
    },
)
