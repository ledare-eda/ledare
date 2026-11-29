# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a test block, which no bench biases",
    no_activity = "a test block, which no bench drives",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("100e-12 m^2"), label = "area")],
            doc = """
                The cell of one least transistor and its tap, a few um^2 on sky130A; the bounds are
                loose, as what is tested is that the layout is drawn, which its sign-off checks
                read. Its ports, b and g, are held by its layout golden's pins and its LVS test.
            """,
        ),
    },
)
