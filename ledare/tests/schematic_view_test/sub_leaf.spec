# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a schematic view hierarchy fixture, which simulates nothing",
    no_activity = "a schematic view hierarchy fixture, which simulates nothing",
    tests = {
        "transistor": test(
            expect = [at_least(schematic().mosfets["M1"].multiplier, 1, label = "multiplier")],
            doc = "The leaf stage's transistor M1 is present.",
        ),
    },
)
