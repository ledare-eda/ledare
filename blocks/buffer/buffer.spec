# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

period = 1 / to(r().rate, "Hz")
load_cv2 = to(r().load * condition().vdd ** 2, "J")

spec(
    no_dc_state = "CMOS logic: no current at rest but leakage",
    activities = {
        "cycling": activity(
            testbench(bench().cycling, period = period),
            stop = 2 * period,
            step = q("1e-12 s"),
            max_step = q("5e-12 s"),
            period = period,
            doc = """
                The input cycling without pause at the use's rate, a rising and a falling edge a
                period, into the use's load: what its use sustains at most, each edge charging or
                discharging the load. Its input is a gate's, copies of its first stage driving it
                from the bench's ideal edges in place of the driver that no use states. Two periods:
                the first from the initial operating point, the input low, as at each period's end,
                and the second, which the electromigration test measures.
            """,
        ),
    },
    tests = {
        "static_levels": test(
            conditions = corners() * temperatures(-40, 125) * supplies(0.9, 1.1),
            measures = [curve := bench().transfer_curve],
            expect = [
                at_most(curve.low, 0.05 * condition().vdd, label = "output_low"),
                at_least(curve.high, 0.95 * condition().vdd, label = "output_high"),
                between(
                    curve.threshold,
                    0.35 * condition().vdd,
                    0.65 * condition().vdd,
                    label = "switching_threshold",
                ),
                at_least(curve.gain, q("20 V/V"), label = "peak_gain"),
            ],
        ),
        "delay": test(
            conditions = corners(),
            measures = [delays := bench().propagation_delay, energy := bench().energy_per_cycle],
            expect = [
                at_most(delays.rising, r().max_delay, label = "rising_delay"),
                at_most(delays.falling, r().max_delay, label = "falling_delay"),
                at_least(
                    energy.energy,
                    load_cv2,
                    label = "energy",
                    doc = """
                        When the input rises, the supply charges the load from ground to its
                        voltage, C V at V: so a cycle takes at least the load's C V^2, a floor that
                        checks the measurement, its sign and its window.
                    """,
                ),
                at_most(
                    energy.energy,
                    r().max_energy_per_load_cv2 * load_cv2,
                    label = "energy_budget",
                ),
            ],
            doc = """
                The delays driving the load, and the energy that a cycle of the input takes from the
                supply.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = """
                The area of the layout that the layout generator draws: the two inverters' cells
                side by side, and the wires between them.
            """,
        ),
    },
)
