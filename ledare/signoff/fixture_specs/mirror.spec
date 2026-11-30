# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "fed": dc_state(bench().fed, typical = True),
    },
    no_activity = "a fixture of a mirror biased at DC",
    tests = {},
)
