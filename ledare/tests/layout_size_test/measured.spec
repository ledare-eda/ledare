# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the layout's size, which simulates nothing",
    no_activity = "a fixture of the layout's size, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("100e-12 m^2"), label = "area")],
            doc = """
                The cell of one transistor and its tap is about 10 um^2 on gf180mcuD; the bounds are
                loose, as what is tested is that the spec's tests measure the layout at all.
            """,
        ),
    },
)
