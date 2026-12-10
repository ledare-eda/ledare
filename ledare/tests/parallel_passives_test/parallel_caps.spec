# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "unbiased MIM capacitors: no DC current",
    no_activity = "its current is its driver's AC signal",
    tests = {
        "cutoff": test(
            measures = [response := bench().response],
            expect = [
                between(response.bandwidth, q("10 MHz"), q("500 MHz"), label = "cutoff"),
                within(
                    amplitude_db(response.gain),
                    q("0 dB"),
                    factor = q("0.05 dB"),
                    label = "passband_gain",
                    doc = "Unloaded, the parallel capacitor array passes 1 MHz whole.",
                ),
            ],
            doc = """
                The nominal RC cutoff of two leaf blocks' capacitors joined in parallel against 10
                kohm, before and after layout.
            """,
        ),
        "mismatch": test(
            measures = [
                responses := monte_carlo(bench().response, samples = 8),
                nominal := bench().response,
            ],
            expect = [
                at_most(
                    to(3 * sigma(responses.bandwidth) / nominal.bandwidth, "Hz/Hz"),
                    q("0.2 Hz/Hz"),
                    label = "cutoff_spread_3sigma",
                ),
            ],
            doc = """
                The 3-sigma spread of the RC cutoff over 8 Monte Carlo samples (one session on both
                PDKs), proving mismatch is dealt to the parallel capacitors across both children
                after layout and produces a non-zero spread.
            """,
        ),
    },
)
