# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

budget = r().stage_load - r().wiring_capacitance

spec(
    no_dc_state = "capacitors only: no DC current",
    no_activity = "its plates switch when its parent drives them",
    tests = {
        "linearity": test(
            measures = [weights := bench().weights],
            expect = [
                at_most(
                    every(weights.dnl_magnitude[1:]),
                    r().max_systematic,
                    label = "dnl",
                    doc = """
                        A step's DNL is named by the code that it reaches, from 1, as INL is by its
                        code.
                    """,
                ),
                at_most(every(weights.inl_magnitude), r().max_systematic, label = "inl"),
                at_least(weights.gain, r().min_gain, label = "gain"),
                at_most(
                    weights.capacitance,
                    budget,
                    label = "capacitance_budget",
                    doc = """
                        The stage's amplifier drives the array and the wiring between them as one
                        load, so the array's capacitance, with its top plate's to vss, which comes
                        with it, may be at most that load less the wiring's share.
                    """,
                ),
            ],
            doc = """
                DNL and INL from the bits' weights, the gain, and the array's capacitance with its
                top plate's, without mismatch. Corners and temperature don't change the ratios: the
                PDKs' corners vary only transistors, and the capacitors' temperature coefficients
                scale every unit alike.
            """,
        ),
        "area": test(
            expect = [
                at_least(layout().width, r().min_width, label = "width"),
                at_most(layout().area, r().max_area, label = "area"),
            ],
            doc = """
                The width and area of the layout that the layout generator draws: at least the width
                of the column that the array gives the blocks on its top edge.
            """,
        ),
        "mismatch": test(
            measures = [weights := monte_carlo(bench().weights, samples = 50)],
            expect = [
                at_most(
                    every(3 * sigma(weights.dnl[1:])),
                    r().max_mismatch_3sigma,
                    label = "dnl_3sigma",
                    doc = "A step's DNL is named by the code that it reaches, from 1.",
                ),
                at_most(
                    every(3 * sigma(weights.inl)),
                    r().max_mismatch_3sigma,
                    label = "inl_3sigma",
                ),
            ],
            doc = """
                The spread of DNL and INL from the capacitors' mismatch at every code, over Monte
                Carlo samples.
            """,
        ),
    },
)
