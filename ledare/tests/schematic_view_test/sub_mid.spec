# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a schematic view hierarchy fixture, which simulates nothing",
    no_activity = "a schematic view hierarchy fixture, which simulates nothing",
    tests = {
        "first_stage": test(
            expect = [at_least(p().first.input.multiplier, 1, label = "multiplier")],
            doc = "The mid-level block carries its first stage's parameters.",
        ),
    },
)
