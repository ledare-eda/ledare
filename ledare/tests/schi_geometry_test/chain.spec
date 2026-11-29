# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of a geometry drawn schematic, which simulates nothing",
    no_activity = "a fixture of a geometry drawn schematic, which simulates nothing",
    tests = {
        "stage_parameters": test(
            expect = [at_least(p().stage.input.multiplier, 1, label = "multiplier")],
            doc = "The chain carries its child stage's input transistor multiplier.",
        ),
    },
)
