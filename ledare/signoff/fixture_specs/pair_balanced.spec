# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "balanced": dc_state(bench().held, typical = True),
    },
    no_activity = "a fixture",
    no_steering = "a follower of a DC level",
    tests = {},
)
