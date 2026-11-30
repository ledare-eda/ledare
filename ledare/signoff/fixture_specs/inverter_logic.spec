# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

cycle = q("2e-9 s")

spec(
    no_dc_state = "CMOS logic: no current at rest but leakage",
    activities = {
        "cycling": activity(
            bench().toggling,
            stop = 2 * cycle,
            step = q("1e-12 s"),
            max_step = q("5e-12 s"),
            period = cycle,
            doc = "Two periods of its input, the second measured.",
        ),
    },
    tests = {},
)
