# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)
period = 1 / r().switching_frequency
edge = 0.01 * period
drop_budget = r().max_drop_per_supply * condition().vdd

spec(
    no_dc_state = """
        a converter's stage switches without pause: its use, a supply of 0.9 to 1.1 of nominal into
        an output at half of it, never holds either switch on, as a converter in dropout holds its
        high side
    """,
    activities = {
        "switching": activity(
            bench().converter,
            stop = 12 * period,
            step = edge,
            max_step = edge,
            period = period,
            doc = """
                The converter switching at its use's rate, duty cycle and dead time, into its
                inductor and its load at the load's current: what its use sustains, lx falling below
                vss in each dead time. Its gates' edges are ideal, as no use states what drives
                them. Twelve periods from the initial operating point, as the switching's test
                simulates them, the last of which is periodic.
            """,
        ),
    },
    tests = {
        "high_side_drop": test(
            conditions = pvt,
            measures = [high := bench().high_side_drop],
            expect = [
                at_least(
                    condition().vdd - high.voltages["lx"],
                    q("0 V"),
                    label = "drop",
                    doc = """
                        MP passes the current from vdd to lx, so lx is below vdd: a floor that
                        checks the measurement, its sign.
                    """,
                ),
                at_most(
                    condition().vdd - high.voltages["lx"],
                    drop_budget,
                    label = "drop_budget",
                    holds = "SUPPLY_WIRING",
                    doc = """
                        Its budget, the requirements' fraction of the supply, which holds a PDK's
                        guideline on a supply's wiring too, as its wiring's extracted resistance
                        adds to the drop after layout.
                    """,
                ),
            ],
            doc = """
                How far MP drops the load's current, from vdd's pin to lx's: the switch's resistance
                and its wiring's together.
            """,
        ),
        "low_side_drop": test(
            conditions = pvt,
            measures = [low := bench().low_side_drop],
            expect = [
                at_least(-low.voltages["lx"], q("0 V"), label = "drop"),
                at_most(
                    -low.voltages["lx"],
                    drop_budget,
                    label = "drop_budget",
                    holds = "SUPPLY_WIRING",
                    doc = """
                        Its budget, the requirements' fraction of the supply, which holds a PDK's
                        guideline on a supply's wiring too, as its wiring's extracted resistance
                        adds to the drop after layout.
                    """,
                ),
            ],
            doc = "How far MN drops the load's current, from vss's pin to lx's.",
        ),
        "switching": test(
            conditions = corners() * temperatures(-40, 125) * supplies(0.9, 1.1),
            measures = [switching := bench().switching],
            expect = [
                between(
                    switching.undershoot,
                    q("0 V"),
                    r().max_undershoot,
                    label = "undershoot",
                    doc = """
                        lx falls below vss in each dead time, as the stage's statement of MN's drain
                        junction says: a floor that checks it.
                    """,
                ),
                within(
                    switching.inductor_current,
                    r().load_current,
                    relative = 0.1,
                    label = "inductor_current",
                    doc = """
                        The bench's premise: the inductor carries the load's current, within a
                        tenth, as the stage's drops and the diode's lower the output.
                    """,
                ),
                at_least(
                    switching.inductor_minimum,
                    q("0 A"),
                    label = "inductor_minimum",
                    doc = """
                        The bench's premise: it conducts continuously, its current never reversing.
                    """,
                ),
                at_most(
                    switching.inductor_drift,
                    0.001,
                    label = "inductor_drift",
                    doc = """
                        The bench's premise: the period is periodic, its average current as the
                        period before's, within a thousandth, the transient's reltol, within which
                        ngspice gives each time point, so that the period that the electromigration
                        and voltage checks read is periodic to the simulation's own accuracy
                        (README.md, "Bench").
                    """,
                ),
                at_least(switching.energy, q("0 J"), label = "energy"),
                at_most(switching.energy, r().max_energy_per_cycle, label = "energy_budget"),
            ],
            doc = """
                The converter's last period: lx's undershoot in the dead times, which MN's body
                diode clamps, and the energy that the stage and its gates' drivers lose.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The area of the layout that the layout generator draws.",
        ),
    },
)
