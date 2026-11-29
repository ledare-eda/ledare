# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the stick diagrams' actions, which simulates nothing",
    no_activity = "a fixture of the stick diagrams' actions, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("2000e-12 m^2"), label = "area")],
            doc = """
                The cell drawn from a diagram that continues its turned child's upright tap rail by
                a column; the bounds are loose, as what is tested is that the layout is drawn at
                all. Its ports, d, g and s, are held by its layout golden's pins and its LVS test,
                and the width at which it continues the rail by tapping_upright_test.
            """,
        ),
    },
)
