# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of a turned subcell's upright rail, which simulates nothing",
    no_activity = "a fixture of a turned subcell's upright rail, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("2000e-12 m^2"), label = "area")],
            doc = """
                The cell drawn from a diagram whose one subcell, turned a quarter, stands its rail
                upright, which a column continues; the bounds are loose, as what is tested is that
                the block is drawn at all. Its ports are held by its layout golden's pins and its
                LVS test, and the width at which it continues the rail by cut_upright_test.
            """,
        ),
    },
)
