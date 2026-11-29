# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of a script's cut across its axis, which simulates nothing",
    no_activity = "a fixture of a script's cut across its axis, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("1000e-12 m^2"), label = "area")],
            doc = """
                The cell drawn from a script with pairs cut across its axis into two subcells; the
                bounds are loose, as what is tested is that the block is drawn at all. Its symmetry
                is held by its symmetry test, its ports by its layout golden's pins and its LVS
                test.
            """,
        ),
    },
)
