# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "midway": dc_state(bench().midway, typical = True),
    },
    no_activity = "the inverter held midway, biased at DC",
    tests = {},
)
