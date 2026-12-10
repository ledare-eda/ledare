# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125)
target = q("1 A/A") * p().ratio
typical = q("10e-6 A")

spec(
    dc_states = {
        "typical_input": dc_state(
            testbench(bench().mirror, input_current = typical),
            typical = True,
            doc = """
                10 uA in and the output at half the supply, as the mismatch test simulates the
                mirror: where the symmetry test compares the drops in M1's and M2's wiring.
            """,
        ),
    },
    no_activity = "biased at DC: a current mirror, whose DC state carries its current",
    tests = {
        "ratio": test(
            conditions = pvt * sweep("iin", q("5e-6 A"), q("20e-6 A")),
            measures = [mirror := bench().swept_input],
            expect = [
                within(
                    mirror.currents["VOUT"] / condition()["iin"],
                    target,
                    relative = r().max_ratio_error,
                    label = "current_ratio",
                    doc = """
                        The output's current over the input's, a ratio of currents in A/A, within
                        its relative error of ratio, a count of the input's copies, stated in A/A
                        (target).
                    """,
                ),
            ],
            doc = """
                The ratio over corners and temperatures, without mismatch, at the lowest and highest
                input currents, 5 and 20 uA, an axis of the block's own, which the bench's
                swept_input reads.
            """,
        ),
        "current": test(
            conditions = pvt,
            measures = [mirror := bench().highest_input],
            expect = [
                at_most(mirror.currents["VOUT"], r().max_output_current, label = "current_budget"),
            ],
            doc = """
                The output's current at the highest input of the ratio's sweep, with the output at
                half the supply: what the mirror costs.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The area of the layout that the layout generator draws.",
        ),
        "mismatch": test(
            measures = [mirrors := monte_carlo(bench().typical_input, samples = 40)],
            expect = [
                at_most(
                    to(3 * sigma(mirrors.currents["VOUT"] / typical) / target, "1"),
                    r().max_ratio_3sigma,
                    label = "ratio_3sigma",
                    doc = """
                        Each sample's ratio, its output's current over its input's, in A/A; their
                        3-sigma spread over the target, in A/A too, a ratio of ratios, (A/A)/(A/A),
                        of dimension 1, an estimate of a number, which the spec states in 1, as the
                        Python spec's .stated("1") did.
                    """,
                ),
                within(
                    mean(mirrors.currents["VOUT"] / typical),
                    target,
                    relative = r().max_ratio_error,
                    label = "ratio_mean",
                    doc = """
                        The samples' mean ratio, within the ratio's relative error of its target.
                    """,
                ),
            ],
            doc = """
                The spread of the current ratio from device mismatch, over 40 Monte Carlo samples at
                the nominal condition, at the typical input, 10 uA.
            """,
        ),
    },
)
