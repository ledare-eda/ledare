# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of rows of capacitor units, which simulates nothing",
    no_activity = "a fixture of rows of capacitor units, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("5000e-12 m^2"), label = "area")],
            doc = """
                Two rows of a few units over their tie; the bounds are loose, as what is tested is
                that the layout is drawn, and its checks.
            """,
        ),
    },
)
