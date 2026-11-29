# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of passives in subcells turned a quarter, which simulates nothing",
    no_activity = "a fixture of passives in subcells turned a quarter, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("5000e-12 m^2"), label = "area")],
            doc = """
                The cell drawn from a diagram whose passives stand in subcells turned a quarter; the
                bounds are loose, as what is tested is that the block is drawn at all. Its ports are
                held by its layout golden's pins and its LVS test, and its passives' sizes as LVS
                and the extraction read them by cut_turned_passives_test.
            """,
        ),
    },
)
