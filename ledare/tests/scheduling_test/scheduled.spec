# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of scheduling, a resistor alone",
    no_activity = "a fixture of scheduling, a resistor alone",
    tests = {
        "conditions": test(
            conditions = temperatures(0, 1, 2, 3, 4, 5),
            expect = [
                between(condition().temperature, q("0 degC"), q("5 degC"), label = "temperature"),
            ],
            doc = """
                Six conditions, which no simulation measures: cases that the check deals to its
                shards.
            """,
        ),
        "statistic": test(
            measures = [currents := monte_carlo(bench().current, samples = 12)],
            expect = [
                at_most(3 * sigma(currents.currents["VA"]), q("3e-5 A"), label = "spread_3sigma"),
            ],
            doc = """
                The current's 3-sigma spread over 12 Monte Carlo samples, which Ledare's estimate of
                the resistor's mismatch spreads on gf180mcuD, whose models draw none of it.
            """,
        ),
        "keyed_statistic": test(
            conditions = temperatures(-40, 40, 125),
            measures = [
                currents := monte_carlo(bench().current, samples = 5),
                nominal := bench().current,
            ],
            expect = [
                at_most(3 * sigma(currents.currents["VA"]), q("3e-5 A"), label = "spread_3sigma"),
                within(
                    to(mean(currents.currents["VA"]) / nominal.currents["VA"], "A/A"),
                    q("1 A/A"),
                    absolute = q("0.02 A/A"),
                    label = "mean",
                ),
            ],
            doc = """
                5 samples at each of three temperatures, a population of its own at each: their
                spread, and their mean within 2 % of the nominal current at the same temperature,
                which the test measures beside them. The resistor's current moves with the
                temperature, about 88 uA at -40 degC, 97 uA at 40 degC and 103 uA at 125 degC, so a
                condition that read another temperature's population would fall at least 5 % from
                its nominal, beyond the window even at its samples' 95 % bound, where its own falls
                within 1.3 %.
            """,
        ),
        "shared_statistic": test(
            measures = [currents := monte_carlo(bench().current, samples = 12)],
            expect = [
                at_most(3 * sigma(currents.currents["VA"]), q("3e-5 A"), label = "spread_3sigma"),
            ],
            doc = """
                The statistic's population again, which the pool shares with it and simulates once.
            """,
        ),
    },
)
