# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a schematic view hierarchy fixture, which simulates nothing",
    no_activity = "a schematic view hierarchy fixture, which simulates nothing",
    tests = {
        "leaf_child": test(
            expect = [at_least(p().leaf.input.multiplier, 1, label = "multiplier")],
            doc = "The top block carries its leaf child's parameters.",
        ),
    },
)
