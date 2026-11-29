# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the subcells' chains, which simulates nothing",
    no_activity = "a fixture of the subcells' chains, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("2000e-12 m^2"), label = "area")],
            doc = """
                The cell drawn from a diagram whose subcells nest two levels deep; the bounds are
                loose, as what is tested is that the block's layout is drawn of its subcells' cells,
                each level's of the level's below, at all. Its ports, d, g and s, are held by its
                layout golden's pins and its LVS test.
            """,
        ),
    },
)
