# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

target = p().bottom_units / (p().top_units + p().bottom_units)
target_ratio = q("1 V/V") * target
pvt = corners() * temperatures(-40, 27, 125)
width = max(
    pdk().resistor_classes["poly_high"].fixed_width_nm,
    pdk().resistor_classes["poly_high"].min_width_nm,
)
squares = p().unit_length / width
unit_resistance = (
    to(pdk().resistor_classes["poly_high"].sheet_resistance, "ohm/sq") * squares
    + to(pdk().resistor_classes["poly_high"].end_resistance, "ohm")
)
resistance_estimate = to(unit_resistance * (p().top_units + p().bottom_units), "ohm")

spec(
    dc_states = {
        "across_supply": dc_state(
            bench().across_supply,
            typical = True,
            doc = """
                The divider across the supply, as the ratio's and the current's tests simulate it:
                its current flows through every resistor.
            """,
        ),
    },
    no_activity = "biased at DC: resistors across the supply, whose DC state carries their current",
    tests = {
        "ratio": test(
            conditions = pvt,
            measures = [divider := bench().divider],
            expect = [
                within(
                    divider.voltages["out"] / condition().vdd,
                    target_ratio,
                    relative = r().max_ratio_error,
                    label = "ratio",
                    doc = """
                        The output's voltage over the supply's, a ratio of voltages in V/V, within
                        its relative error of bottom / (top + bottom), the units' counts' ratio, a
                        number, stated in V/V (target_ratio).
                    """,
                ),
            ],
            doc = "The ratio over corners and temperatures, without mismatch.",
        ),
        "ratio_spread": test(
            measures = [dividers := monte_carlo(bench().divider, samples = 64)],
            expect = [
                at_most(
                    3 * sigma(dividers.voltages["out"] / condition().vdd) / target,
                    r().max_ratio_3sigma,
                    label = "ratio_3sigma",
                    holds = "RESISTOR_SIZE",
                    doc = """
                        Each sample's ratio, its output's voltage over the supply's, in V/V; their
                        3-sigma spread over the target, a number, so in V/V. It holds a PDK's
                        guideline on resistors' size, which the sign-off table rates by it.
                    """,
                ),
            ],
            doc = """
                The ratio's 3-sigma spread from its units' mismatch, relative to its target, over 64
                Monte Carlo samples at the nominal condition, eight of each PDK's sessions, at which
                the 95 % upper bound of a standard deviation is 1.17 times its estimate: the spread
                that its resistors' mismatch gives what its use requires.
            """,
        ),
        "current": test(
            conditions = pvt,
            measures = [divider := bench().divider],
            expect = [at_most(divider.currents["VIN"], r().max_current, label = "current_budget")],
            doc = "The current that the divider draws from its input, the supply.",
        ),
        "resistance": test(
            measures = [divider := bench().divider],
            expect = [
                within(
                    condition().vdd / divider.currents["VIN"],
                    resistance_estimate,
                    relative = 0.1,
                    label = "total_resistance",
                    doc = """
                        The supply over the current, within 10 % of the units' estimate from the
                        PDK's descriptor: each unit its sheet resistance times its squares, its
                        length over its width, plus its ends. The width is the class's fixed one
                        where it has one, else its least, the larger of the two, as a fixed width is
                        at least the least, where the schematic draws the units.
                    """,
                ),
            ],
            doc = """
                The total resistance against the estimate from the PDK's sheet and end resistance,
                at the nominal condition: a check of the circuit against the PDK's descriptor, not
                what a use requires.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The area of the layout that the layout generator draws.",
        ),
    },
)
