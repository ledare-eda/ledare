# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of Ledare's tests, which simulates nothing",
    no_activity = "a fixture of Ledare's tests, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("2000e-12 m^2"), label = "area")],
            doc = """
                The via stacks over the stage that it places; the bounds are loose, as what is
                tested is that the diagram that places them is drawn at all. Its ports are held by
                its LVS tests.
            """,
        ),
    },
)
