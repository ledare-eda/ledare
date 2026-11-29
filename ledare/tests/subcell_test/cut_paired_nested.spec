# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the cut's symmetry, which simulates nothing",
    no_activity = "a fixture of the cut's symmetry, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("2000e-12 m^2"), label = "area")],
            doc = """
                The cell drawn from a diagram with pairs cut across its axis into two subcells,
                mirrored by a third; the bounds are loose, as what is tested is that the block is
                drawn at all. Its axis is held by cut_paired_nested_test, its ports by its layout
                golden's pins and its LVS test.
            """,
        ),
    },
)
