# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the stick diagrams' actions, which simulates nothing",
    no_activity = "a fixture of the stick diagrams' actions, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("2000e-12 m^2"), label = "area")],
            doc = """
                The cell that places the MIM capacitor's block turned a quarter; the bounds are
                loose, as what is tested is that the layout is drawn at all. Its ports, a, b and s,
                its child's pins, are held by its layout golden's pins and its LVS test.
            """,
        ),
    },
)
