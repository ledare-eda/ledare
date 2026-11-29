# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of a script's subcells with arguments, which simulates nothing",
    no_activity = "a fixture of a script's subcells with arguments, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("1000e-12 m^2"), label = "area")],
            doc = """
                Three transistors over their taps, each drawn by a call of a function with
                arguments; the bounds are loose, as what is tested is that the layout is drawn at
                all.
            """,
        ),
    },
)
