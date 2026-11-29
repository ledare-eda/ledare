# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "operating": dc_state(bench().operating, typical = True),
    },
    no_activity = "DC-only test fixture for default_box symbol fallback.",
    no_steering = "single-ended inverter test fixture",
    tests = {
        "op": test(
            measures = [op := bench().op],
            expect = [at_most(op.currents["VDD"], q("1 A"), label = "supply_current")],
        ),
    },
)
