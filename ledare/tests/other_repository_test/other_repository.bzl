# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A repository of another module's, as a project that uses Ledare has, with
a block of its own: one transistor drawn from its stick diagram, whose
targets //ledare/tests/other_repository_test holds to what a block of
another repository needs (BUILD.bazel there)."""

_BUILD = """load("@ledare//ledare:ledare.bzl", "ledare_block", "ledare_verification")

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

# A finished block of another repository, with a zero-simulation spec and
# exceptions, plus a hand-written alias forwarding its companion targets
# including `<alias>_<pdk>_child_baselines` for cross-repository deduplication
# tests and `<alias>_<pdk>_matching_evidence` for its parents' matching
# indices.
ledare_verification(
    name = "finished_cell_verification",
    bench = "finished_cell.bench",
    parameters_message = "ledare.NoParameters",
    requirements_message = "ledare.NoRequirements",
    spec = "finished_cell.spec",
    deps = ["@ledare//ledare:parameters_proto"],
)

ledare_block(
    name = "finished_cell",
    exceptions = "finished_cell_exceptions.txtpb",
    layout = "cell.stk",
    parameters_files = {"gf180mcuD": "parameters.txtpb"},
    parameters_message = "ledare.NoParameters",
    pdks = {"gf180mcuD": "@ledare//pdks/gf180mcuD"},
    schematic = "cell.schi.star",
    verification = ":finished_cell_verification",
)

alias(
    name = "finished_cell_alias",
    actual = ":finished_cell",
)

[
    alias(
        name = "finished_cell_alias" + suffix,
        actual = ":finished_cell" + suffix,
        tags = ["manual"] if suffix in (
            "_block_under_test_files",
            "_gf180mcuD_child_baselines",
            "_gf180mcuD_matching_evidence",
        ) else [],
        visibility = ["//visibility:public"],
    )
    for suffix in [
        "_block_under_test_files",
        "_cells",
        "_gf180mcuD_child_baselines",
        "_gf180mcuD_matching_evidence",
        "_schematic",
        "_schematic_circuits",
        "_schematic_views",
    ]
]
"""

_BENCH = """bench(
    measurements = {},
)
"""

_SPEC = """spec(
    no_dc_state = "a fixture of another repository, which simulates nothing",
    no_activity = "a fixture of another repository, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("2000e-12 m^2"), label = "area")],
        ),
    },
)
"""

_EXCEPTIONS = """# proto-file: ledare/exceptions.proto
# proto-message: ledare.Exceptions

target: "finished_cell"

unchecked {
  check: "electromigration"
  why: "a fixture of another repository, which simulates nothing: its spec declares no DC state and no activity"
}

guideline_decline {
  check: "butted_taps"
  pdk: "gf180mcuD"
  why: "a fixture whose subject isn't the butted taps"
  item { name: "M1" }
}

guideline_decline {
  check: "redundant_cuts"
  pdk: "gf180mcuD"
  why: "the lowering finds no room for a second cut at its vias"
  item { name: "s: via1" at_most: 1 }
  item { name: "s: via2" at_most: 1 }
}
"""

_SCHEMATIC = '''"""One transistor, its source tied to the bulk, of another module's
repository."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = 1000, l = 500)
'''

_DIAGRAM = """layout(
    interface = interface(
        exports = [
            expose(port("d"), edge_part(d_col, "top")),
            expose(port("g"), edge_part(g_col, "bottom")),
            expose(port("s"), s_col),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(s_rail, m1),
                d_col := column(net("d"), to = "top"),
                g_col := column(net("g"), to = "bottom"),
                right_end(s_rail, m1),
                s_col := column(net("s"), to = ["top", "bottom"]),
            ],
            rows = [
                s_rail := rail(net("s"), contacts(m1), s_col),
                t_d := track(wire(net("d"), in_order(contacts(m1), d_col))),
                m1 := row("M1", sd = "up"),
                t_g := track(wire(net("g"), in_order(gate(m1), g_col))),
            ],
        ),
    ],
    statements = [
        single_cuts([net("s")]),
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
    rctx.file("cell/finished_cell.bench", _BENCH)
    rctx.file("cell/finished_cell.spec", _SPEC)
    rctx.file("cell/finished_cell_exceptions.txtpb", _EXCEPTIONS)

    # Its golden file, which the test reads and `--update` writes: empty,
    # as no test here reads it, and an update is refused.
    rctx.file("cell/cell_layout_golden.txtpb", "")

other_repository_fixture = repository_rule(
    implementation = _other_repository_fixture_impl,
    doc = "A repository with a block of its own, cell//:cell, as another module's.",
)
