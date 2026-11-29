# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

period = q("2e-9 s")

spec(
    no_dc_state = "a test block, whose gate only its activity drives",
    activities = {
        "kicked": activity(
            bench().kicked,
            stop = 2 * period,
            step = q("1e-12 s"),
            max_step = q("5e-12 s"),
            period = period,
            doc = "Two periods of the gate driven past the supply, the second measured.",
        ),
    },
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("100e-12 m^2"), label = "area")],
            doc = """
                The cell of one least transistor and its tap, a few um^2 on sky130A; the bounds are
                loose, as what is tested is that the layout is drawn, whose voltages its activity
                holds. Its ports, b and g, are held by its layout golden's pins and its LVS test.
            """,
        ),
    },
)
