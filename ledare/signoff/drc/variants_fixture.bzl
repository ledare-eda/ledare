# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The layout of variants_action_test, which no block draws: a GDS and its
cells written by variants_fixture.py, as the LedareLayoutInfo that DRC's
action reads (`layout_drc`: its `pdk`, `gds` and `cells` alone)."""

load("//ledare/layout:layout.bzl", "LedareLayoutInfo")

def _variants_fixture_layout_impl(ctx):
    gds = ctx.actions.declare_file(ctx.label.name + ".gds")
    cells = ctx.actions.declare_file(ctx.label.name + "_cells.binpb")
    ctx.actions.run(
        executable = ctx.executable._write,
        arguments = ["--gds=" + gds.path, "--cells=" + cells.path],
        outputs = [gds, cells],
        mnemonic = "LedareDrcFixture",
        progress_message = "Writing the layout of %{label}",
    )
    return [
        DefaultInfo(files = depset([gds, cells])),
        LedareLayoutInfo(
            block = str(ctx.label),
            cells = cells,
            gds = gds,
            pdk = "gf180mcuD",
        ),
    ]

variants_fixture_layout = rule(
    implementation = _variants_fixture_layout_impl,
    attrs = {
        "_write": attr.label(
            default = "//ledare/signoff/drc:variants_fixture",
            executable = True,
            cfg = "exec",
        ),
    },
)
