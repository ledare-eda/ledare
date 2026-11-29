# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the procedural layouts' actions, which simulates nothing",
    no_activity = "a fixture of the procedural layouts' actions, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("1000e-12 m^2"), label = "area")],
            doc = """
                The cell of a pair and its tap is a few tens of um^2; the bounds are loose, as what
                is tested is that the layout is drawn at all.
            """,
        ),
    },
)
