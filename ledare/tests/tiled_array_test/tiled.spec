# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "unbiased MIM capacitors: no DC current",
    no_activity = "its current is its driver's AC signal",
    tests = {
        "cutoff": test(
            measures = [response := bench().response],
            expect = [
                between(response.bandwidth, q("1 MHz"), q("100 MHz"), label = "cutoff"),
                within(
                    amplitude_db(response.gain),
                    q("0 dB"),
                    factor = q("0.05 dB"),
                    label = "passband_gain",
                    doc = "Unloaded, the array passes 100 kHz whole.",
                ),
            ],
            doc = """
                The nominal RC cutoff of the array's 256 units, one capacitor a bit, against 1 kohm,
                before and after layout.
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
                The 3-sigma spread of the RC cutoff over 8 Monte Carlo samples, each extracted unit
                of a bit drawn in four tiles dealt a draw of its bit's capacitor's.
            """,
        ),
    },
)
