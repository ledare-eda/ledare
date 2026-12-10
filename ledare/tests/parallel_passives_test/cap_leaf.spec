# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "unbiased MIM capacitors: no DC current",
    no_activity = "its current is its driver's AC signal",
    tests = {
        "cutoff": test(
            measures = [response := bench().response],
            expect = [
                between(response.bandwidth, q("10 MHz"), q("1000 MHz"), label = "cutoff"),
                within(
                    amplitude_db(response.gain),
                    q("0 dB"),
                    factor = q("0.05 dB"),
                    label = "passband_gain",
                    doc = "Unloaded, the capacitor array passes 1 MHz whole.",
                ),
            ],
            doc = "The nominal RC cutoff of the leaf block's two MIM capacitors against 10 kohm.",
        ),
    },
)
