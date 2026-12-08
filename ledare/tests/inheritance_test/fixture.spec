# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a sign-off inheritance fixture that simulates nothing",
    no_activity = "a sign-off inheritance fixture that simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("50000e-12 m^2"), label = "area")],
            doc = """
                Loose area bound so the block has a valid zero-simulation spec and can be placed as
                a child.
            """,
        ),
    },
)
