# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "balanced": dc_state(bench().held, typical = True),
        "high_inp": dc_state(bench().held, steered = port("inp")),
        "high_inn": dc_state(bench().held, steered = port("inn")),
    },
    no_activity = "a fixture",
    tests = {},
)
