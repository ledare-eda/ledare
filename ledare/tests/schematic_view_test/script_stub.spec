# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a schematic view hierarchy fixture, which simulates nothing",
    no_activity = "a schematic view hierarchy fixture, which simulates nothing",
    tests = {
        "units": test(
            expect = [at_least(p().units, 1, label = "units")],
            doc = "The script child has at least one unit.",
        ),
    },
)
