# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "balanced": dc_state(bench().held, typical = True),
    },
    activities = {
        "slewing": activity(
            bench().held,
            stop = q("20e-9 s"),
            step = q("10e-12 s"),
            period = q("10e-9 s"),
            steered = [port("inn"), port("inp")],
            doc = "Both inputs held above the other in turn; never simulated.",
        ),
    },
    tests = {},
)
