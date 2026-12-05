# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Aspect exposing `SimulationsInfo.listed == False` to `//ledare/spec/gate:pool_gate`."""

load("//ledare:internal.bzl", "INTERNAL")
load("//ledare/spec:simulation.bzl", "SimulationsInfo")

visibility(INTERNAL)

# The tag that keeps a wiring-only fixture out of `pool_gate`'s query, and the
# packages where it may (`EXCLUDE_TAG` and `EXCLUDE_TAG_PACKAGES` in
# `ledare/spec/gate/lib.rs`). The query keeps a tagged pool elsewhere, so this
# aspect sees it and refuses the tag rather than let it hide a pool.
_EXCLUDE_TAG = "no-pool-gate"
_EXCLUDE_TAG_PACKAGE = "ledare/tests/"

def _unlisted_pool_impl(target, ctx):
    if _EXCLUDE_TAG in getattr(ctx.rule.attr, "tags", []) and not (
        ctx.label.repo_name == "" and ctx.label.package.startswith(_EXCLUDE_TAG_PACKAGE)
    ):
        fail("%s: the tag %r excludes only wiring fixtures under //%s from pool_gate; remove it" % (
            ctx.label,
            _EXCLUDE_TAG,
            _EXCLUDE_TAG_PACKAGE,
        ))
    if SimulationsInfo not in target or target[SimulationsInfo].listed:
        return []
    marker = ctx.actions.declare_file(ctx.label.name + "/pool_gate_unlisted")
    ctx.actions.write(
        output = marker,
        content = "%s: unlisted pool\n" % ctx.label,
    )
    return [OutputGroupInfo(pool_gate_unlisted = depset([marker]))]

unlisted_pool = aspect(
    implementation = _unlisted_pool_impl,
    doc = """Marks targets whose `SimulationsInfo.listed` is False in the
`pool_gate_unlisted` output group so `pool_gate` can skip unlisted layout
pools by an explicit configured signal while still refusing active pools that
emit no stage plan. Refuses the `no-pool-gate` tag outside `//ledare/tests/`.""",
)
