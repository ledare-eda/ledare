# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "balanced": dc_state(bench().held, typical = True),
        "high_inp": dc_state(bench().held, steered = "inp"),
    },
    no_activity = "a fixture",
    tests = {},
)
