# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

steered_level = condition().vdd * 0.75

spec(
    dc_states = {
        "midway": dc_state(
            bench().midway,
            typical = True,
            doc = "Its typical DC state, as LoadedSpec's (ledare/signoff/testing.py).",
        ),
        "high": dc_state(
            testbench(bench().held, level = steered_level),
            steered = port("a"),
            doc = "A steered DC state.",
        ),
    },
    activities = {
        "rising": activity(
            testbench(bench().held, level = condition().vdd),
            stop = q("20 ns"),
            step = q("10 ps"),
            period = q("10 ns"),
            steered = port("a"),
            doc = "An activity, steered too.",
        ),
        "cycling": activity(
            bench().pulsed,
            stop = q("20 ns"),
            step = q("10 ps"),
            max_step = q("10 ps"),
            period = q("10 ns"),
            doc = "An activity whose input a pulse drives.",
        ),
        "stepping": activity(
            bench().stepped,
            stop = q("20 ns"),
            step = q("10 ps"),
            period = q("10 ns"),
            doc = "An activity whose input a piecewise linear waveform drives.",
        ),
        "driven": activity(
            bench().driven,
            stop = q("20 ns"),
            step = q("10 ps"),
            period = q("10 ns"),
            doc = "An activity whose input copies of the inverter drive.",
        ),
    },
    tests = {
        "supply": test(
            measures = [supply := bench().supply],
            expect = [at_most(supply.currents["VDD"], q("1 A"), label = "supply")],
        ),
    },
)
