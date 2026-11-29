# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of a drawn schematic's build, which simulates nothing",
    no_activity = "a fixture of a drawn schematic's build, which simulates nothing",
    tests = {
        "transistor": test(
            expect = [at_least(schematic().mosfets["M1"].multiplier, 1, label = "multiplier")],
            doc = """
                The diode-connected transistor, M1, which the drawing places: a schematic without it
                is refused where its check plans. Its two devices, M1 and the resistor R1 that feeds
                it, on the drawing's nets, are held by circuits_test.
            """,
        ),
    },
)
