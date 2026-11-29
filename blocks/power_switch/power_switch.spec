# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)

spec(
    dc_states = {
        "switched_on": dc_state(
            testbench(bench().switched_on, load_current = r().load_current),
            typical = True,
            doc = """
                The switch on, the domain drawing the load current, as the drop's test simulates it.
            """,
        ),
    },
    no_activity = """
        a switch whose wires carry its domain's DC current, which its DC state carries: a parent
        turns it on for conversions, and its gate's charge, at a cycle a conversion, averages about
        a hundredth of that current (13 uA at 10 MS/s on gf180mcuD)
    """,
    tests = {
        "drop": test(
            conditions = pvt,
            measures = [on := bench().drop],
            expect = [
                at_least(
                    condition().vdd - on.voltages["vvdd"],
                    q("0 V"),
                    label = "drop",
                    doc = """
                        The switch passes the current from vdd to vvdd, so vvdd is below vdd: a
                        floor that checks the measurement, its sign.
                    """,
                ),
                at_most(
                    condition().vdd - on.voltages["vvdd"],
                    r().max_drop_per_supply * condition().vdd,
                    label = "drop_budget",
                    holds = "SUPPLY_WIRING",
                    doc = """
                        Its budget, a fraction of the supply, a number, times the supply, which
                        holds a PDK's guideline on a supply's wiring too, as its wiring's extracted
                        resistance adds to the drop after layout.
                    """,
                ),
            ],
            doc = """
                How far the domain's supply stands below vdd at its current, pin to pin, the
                switch's resistance and its wiring's together.
            """,
        ),
        "off_current": test(
            conditions = pvt,
            measures = [off := bench().off_current],
            expect = [
                at_least(-off.currents["LOAD"], q("0 A"), label = "off_current"),
                at_most(
                    -off.currents["LOAD"],
                    r().max_off_current_per_load * r().load_current,
                    label = "supply_current_budget",
                    doc = "Its budget, a fraction of the load current, a number, times it.",
                ),
            ],
            doc = """
                What the switch leaks into the domain while it is off, the domain at ground: its
                cost while the domain sleeps.
            """,
        ),
        "gate_energy": test(
            conditions = corners() * temperatures(-40, 125),
            measures = [gate := bench().gate_energy],
            expect = [
                at_least(gate.energy, q("0 J"), label = "energy"),
                at_most(gate.energy, r().max_gate_energy, label = "energy_budget"),
            ],
            doc = """
                The energy that a cycle of sleep, off and on again, takes from what drives the gate.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The area of the layout that the layout generator draws.",
        ),
    },
)
