# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of a look's mismatch masks, two resistors alone",
    no_activity = "a fixture of a look's mismatch masks, two resistors alone",
    tests = {
        "spread": test(
            conditions = temperatures(27, 85),
            measures = [delays := monte_carlo(bench().delay, samples = 8)],
            expect = [at_most(3 * sigma(delays.rising), q("1e-9 s"), label = "rising_3sigma")],
            doc = """
                The rising delay's 3-sigma spread over 8 Monte Carlo samples, one session of
                gf180mcuD's at each of two temperatures, each a transient, whose sessions merge
                nothing: what a look's query in which every device varies plans too.
            """,
        ),
    },
)
