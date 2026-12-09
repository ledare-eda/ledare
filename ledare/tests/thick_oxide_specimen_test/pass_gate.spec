# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

period = q("10e-9 s")
pvt = corners() * temperatures(-40, 125) * supplies(0.9, 1.1)

spec(
    dc_states = {
        "on": dc_state(
            testbench(bench().held, enable = condition().vdd),
            typical = True,
            doc = """
                The switch on, passing its input, held at three quarters of the supply, to the load
                that pulls its output to ground.
            """,
        ),
    },
    activities = {
        "switching": activity(
            bench().switching,
            stop = 2 * period,
            step = q("1e-12 s"),
            max_step = q("5e-12 s"),
            period = period,
            doc = """
                The switch opening and closing every period, its input held: two periods, the first
                from the initial operating point, the enable low and the output at ground, as at
                each period's end, and the second, which the electromigration test measures.
            """,
        ),
    },
    tests = {
        "passes": test(
            conditions = pvt,
            measures = [on := bench().on],
            expect = [
                at_least(
                    on.voltages["y"],
                    0.55 * condition().vdd,
                    label = "output_on",
                    doc = """
                        Eleven fifteenths of the input, three quarters of the supply: the switch's
                        resistance at most about a third of the load's.
                    """,
                ),
            ],
            doc = """
                The switch on passes its input to the load, through both its 6 V devices, the NMOS
                at the input's level conducting little.
            """,
        ),
        "isolates": test(
            conditions = pvt,
            measures = [off := bench().off],
            expect = [
                at_most(
                    off.voltages["y"],
                    0.01 * condition().vdd,
                    label = "output_off",
                    doc = "A hundredth of the supply: the switch's leakage into the load.",
                ),
            ],
            doc = """
                The switch off, its PMOS's gate at the supply by the core inverter, isolates its
                input.
            """,
        ),
        "switches": test(
            conditions = corners(),
            measures = [delay := bench().delay],
            expect = [
                between(
                    delay.rising,
                    q("1e-12 s"),
                    q("1e-9 s"),
                    label = "turn_on_delay",
                    doc = """
                        The output's rise after the enable's, through the inverter and the switch.
                    """,
                ),
                between(
                    delay.falling,
                    q("1e-12 s"),
                    q("2e-9 s"),
                    label = "turn_off_delay",
                    doc = """
                        The output's fall after the enable's, which the load's time constant, 1 ns,
                        sets once the switch is off.
                    """,
                ),
            ],
            doc = """
                The output follows the enable's edges: a switch that the inverter left half on, or
                that never turned off, would pass no fall to time.
            """,
        ),
    },
)
