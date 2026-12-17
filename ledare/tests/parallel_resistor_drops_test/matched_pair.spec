# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "biased": dc_state(
            bench().biased,
            typical = True,
            doc = "Both halves 0.1 V across, at which the symmetry test measures each one's drops.",
        ),
    },
    no_activity = "DC bias fixture: no switching activity",
    tests = {
        "current": test(
            measures = [op := bench().op],
            expect = [between(op.currents["VA"], q("1 uA"), q("1 mA"), label = "current")],
            doc = "The pair conducts between its ends.",
        ),
    },
)
