# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A repository of another module's, as a project that uses Ledare has, with
a block of its own: one transistor drawn from its stick diagram, whose
targets //ledare/tests/other_repository_test holds to what a block of
another repository needs (BUILD.bazel there)."""

_BUILD = """load("@ledare//ledare:ledare.bzl", "ledare_block")

package(default_visibility = ["//visibility:public"])

# A block without a spec, as work before one, whose layout's targets and
# tools exist all the same.
ledare_block(
    name = "cell",
    layout = "cell.stk",
    layout_golden = "cell_layout_golden.txtpb",
    parameters_files = {"gf180mcuD": "parameters.txtpb"},
    parameters_message = "ledare.NoParameters",
    pdks = {"gf180mcuD": "@ledare//pdks/gf180mcuD"},
    schematic = "cell.schi.star",
)
"""

_SCHEMATIC = '''"""One transistor, its source tied to the bulk, of another module's
repository."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = 1000, l = 500)
'''

_DIAGRAM = """layout(
    frames = [
        frame(
            columns = [
                left_end(s_rail, m1),
                d_col := column("d", to = "top", pin = "top"),
                g_col := column("g", to = "bottom", pin = "bottom"),
                right_end(s_rail, m1),
                s_col := column("s", to = ["top", "bottom"], pin = True),
            ],
            rows = [
                s_rail := rail("s", contacts(m1, "s"), s_col),
                t_d := track(wire("d", contacts(m1, "d"), d_col)),
                m1 := row("M1", sd = "up"),
                t_g := track(wire("g", gate(m1, "g"), g_col)),
            ],
        ),
    ],
    statements = [
        single_cuts(["s"]),
    ],
)
"""

_PARAMETERS = """# proto-file: ledare/parameters.proto
# proto-message: ledare.NoParameters
"""

_ROOT_BUILD = """filegroup(
    name = "pdk_dep_fixture",
    srcs = ["@ledare//pdks/sky130A:sky130A_descriptor_binpb"],
    visibility = ["//visibility:public"],
)
"""

def _other_repository_fixture_impl(rctx):
    rctx.file("BUILD.bazel", _ROOT_BUILD)
    rctx.file("cell/BUILD.bazel", _BUILD)
    rctx.file("cell/cell.schi.star", _SCHEMATIC)
    rctx.file("cell/cell.stk", _DIAGRAM)
    rctx.file("cell/parameters.txtpb", _PARAMETERS)

    # Its golden file, which the test reads and `--update` writes: empty,
    # as no test here reads it, and an update is refused.
    rctx.file("cell/cell_layout_golden.txtpb", "")

other_repository_fixture = repository_rule(
    implementation = _other_repository_fixture_impl,
    doc = "A repository with a block of its own, cell//:cell, as another module's.",
)
