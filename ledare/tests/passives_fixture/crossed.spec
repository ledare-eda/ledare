# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of Ledare's tests, which simulates nothing",
    no_activity = "a fixture of Ledare's tests, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("20000e-12 m^2"), label = "area")],
            doc = """
                The two RCs and the parent's wire through X1; the bounds are loose, as what is
                tested is that it is drawn at all, after layout. Its ports are held by its LVS
                tests, and the wire's join by crossed_test.
            """,
        ),
    },
)
