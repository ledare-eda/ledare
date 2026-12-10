# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "resistors into an unloaded capacitor: no DC current",
    no_activity = "its current is its driver's signal",
    tests = {
        "cutoff": test(
            measures = [response := bench().response],
            expect = [
                between(response.bandwidth, q("10 MHz"), q("10000 MHz"), label = "cutoff"),
                within(
                    amplitude_db(response.gain),
                    q("0 dB"),
                    factor = q("0.05 dB"),
                    label = "passband_gain",
                    doc = "Unloaded, the filter passes 1 MHz whole: a check of the circuit.",
                ),
            ],
            doc = """
                The cutoff, loosely: what is tested is that the filter of turned passives simulates
                from its extraction, the capacitor at its own width and length.
            """,
        ),
    },
)
