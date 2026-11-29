# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "operating": dc_state(bench().operating, typical = True),
    },
    activities = {
        "driven": activity(
            bench().driven,
            stop = q("20 ns"),
            step = q("10 ps"),
            period = q("10 ns"),
        ),
    },
    no_steering = "single-ended inverter test fixture",
    tests = {
        "op": test(
            measures = [op := bench().op],
            expect = [
                at_most(op.currents["VDD"], q("1 A"), label = "supply_current"),
                between(op.voltages["out"], q("0 V"), condition().vdd, label = "output_level"),
            ],
        ),
        "driven_op": test(
            measures = [driven_op := bench().driven_op],
            expect = [
                at_most(driven_op.currents["VDD"], q("1 A"), label = "driven_supply_current"),
                between(
                    driven_op.voltages["y"],
                    q("0 V"),
                    condition().vdd,
                    label = "driven_output_level",
                ),
            ],
        ),
    },
)
