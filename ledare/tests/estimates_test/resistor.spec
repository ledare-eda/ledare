# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of Ledare's estimates, a resistor alone",
    no_activity = "a fixture of Ledare's estimates, a resistor alone",
    tests = {
        "spread": test(
            measures = [
                currents := monte_carlo(bench().current, samples = 64),
                nominal := bench().current,
            ],
            expect = [
                at_most(
                    to(
                        3 * sigma(q("1 V") / currents.currents["VA"])
                        / (q("1 V") / nominal.currents["VA"]),
                        "ohm/ohm",
                    ),
                    q("0.1 ohm/ohm"),
                    label = "spread_3sigma",
                ),
            ],
            doc = """
                The resistance's 3-sigma spread from mismatch alone, over 64 samples, relative to
                its nominal value, in ohm/ohm: 64 samples are eight of gf180mcuD's sessions, whose
                spread's interval at 99.9 % holds it within about a third of the estimate's
                (resistor_report_test). The parent, which places the resistor, measures it alike.
            """,
        ),
    },
)
