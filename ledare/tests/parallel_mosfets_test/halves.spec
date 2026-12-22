# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "on": dc_state(
            bench().pulled,
            typical = True,
            doc = "Both transistors conduct, their gate at a third of the supply.",
        ),
    },
    no_activity = """
        biased at DC: a fixture of transistors in parallel, whose DC state carries its current
    """,
    tests = {
        "current": test(
            measures = [on := bench().on],
            expect = [between(on.currents["VY"], q("0.1e-6 A"), q("10e-3 A"), label = "current")],
            doc = """
                What the two sink, before and after layout; the bounds are loose, as what is tested
                is that each extracted finger is found.
            """,
        ),
        "mismatch": test(
            measures = [samples := monte_carlo(bench().on, samples = 8), nominal := bench().on],
            expect = [
                between(
                    sigma(samples.currents["VY"]) / nominal.currents["VY"],
                    0.0001,
                    1,
                    label = "current_spread",
                ),
            ],
            doc = """
                The spread of what the two sink over 8 Monte Carlo samples: that mismatch is dealt
                before layout and after. Whose each finger's is, parallel_mosfets_test holds.
            """,
        ),
    },
)
