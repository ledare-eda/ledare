# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a block's layout action drew of its routing, for the tests that
read it: the lowering's Drawn message and the rows that it drew on, the
drawing program's `--drawn` and `--lowered-rows`, which `block_layout`
gives its views (`LedareLayoutViewInfo`) and no output group, and the
schematic's circuit that it drew."""

load("//ledare/layout:layout.bzl", "LedareLayoutViewInfo")

def _lowered_impl(ctx):
    view = ctx.attr.layout[LedareLayoutViewInfo]
    if view.drawn == None or view.lowered_rows == None:
        fail("%s drew no routing from a diagram or a script" % ctx.attr.layout.label)
    files = [view.drawn, view.lowered_rows, view.circuit]
    return [DefaultInfo(files = depset(files), runfiles = ctx.runfiles(files = files))]

lowered = rule(
    implementation = _lowered_impl,
    doc = """The lowering's Drawn message, its lowered rows and the
schematic's circuit of `layout`, a `block_layout` (`<block>_<pdk>_layout`),
in that order.""",
    attrs = {
        "layout": attr.label(mandatory = True, providers = [LedareLayoutViewInfo]),
    },
)
