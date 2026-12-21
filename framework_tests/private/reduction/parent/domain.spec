# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "on": dc_state(
            testbench(bench().awake, current = r().load),
            typical = True,
            doc = "The header supplies the domain.",
        ),
    },
    no_activity = "This test compares two simulations of a layoutless parent.",
    tests = {
        "awake": test(
            conditions = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1),
            measures = [on := bench().on],
            expect = [
                at_most(on.voltages["sleep"], 0.05 * condition().vdd, label = "gate_low"),
                at_least(condition().vdd - on.voltages["vvdd"], q("0 V"), label = "drop"),
                at_most(
                    condition().vdd - on.voltages["vvdd"],
                    0.01 * condition().vdd,
                    label = "drop_budget",
                ),
            ],
            doc = "Check that the inverter turns the header on and measure the drop.",
        ),
        "cycle": test(
            conditions = corners(),
            measures = [cycle := bench().cycle_energy],
            expect = [
                at_least(cycle.energy, q("0 J"), label = "energy"),
                at_most(cycle.energy, q("50e-12 J"), label = "budget"),
            ],
            doc = "Include the energy spent charging the internal gate.",
        ),
    },
)
