# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only helper rules that expose a block's drawn `cells.binpb` from its
`name_<pdk>_gds` target's `LedareCellsInfo` provider and its schematic
`circuit.binpb` from its `name_<pdk>_schematic_circuit` target's
`LedareCircuitInfo` provider, without running fill, DRC, LVS, or
simulations."""

load("//ledare/layout:layout.bzl", "LedareCellsInfo", "LedareCircuitInfo")

visibility(["//framework_tests/private/...", "//ledare/..."])

def _cells_file_impl(ctx):
    cells = ctx.attr.gds[LedareCellsInfo].cells
    return [
        DefaultInfo(
            files = depset([cells]),
            runfiles = ctx.runfiles(files = [cells]),
        ),
    ]

cells_file = rule(
    implementation = _cells_file_impl,
    attrs = {
        "gds": attr.label(
            mandatory = True,
            providers = [LedareCellsInfo],
        ),
    },
)

def _circuit_file_impl(ctx):
    circuit = ctx.attr.circuit[LedareCircuitInfo].circuit
    return [
        DefaultInfo(
            files = depset([circuit]),
            runfiles = ctx.runfiles(files = [circuit]),
        ),
    ]

circuit_file = rule(
    implementation = _circuit_file_impl,
    attrs = {
        "circuit": attr.label(
            mandatory = True,
            providers = [LedareCircuitInfo],
        ),
    },
)
