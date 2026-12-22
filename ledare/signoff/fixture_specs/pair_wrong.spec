# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "balanced": dc_state(bench().held, typical = True),
        "held_high": dc_state(
            bench().held,
            steered = port("tail"),
            doc = "A port that no pair maps to another input, which the check refuses.",
        ),
    },
    no_activity = "a fixture",
    tests = {},
)
