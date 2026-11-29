# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture testing an aliased child block in parameters_view, simulating nothing",
    no_activity = "a fixture testing an aliased child block in parameters_view, simulating nothing",
    tests = {
        "transistor": test(
            expect = [at_least(schematic().mosfets["M1"].multiplier, 1, label = "multiplier")],
            doc = "Holds M1 in place so the leaf fixture has a valid spec.",
        ),
    },
)
