# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "biased": dc_state(
            bench().biased,
            typical = True,
            doc = """
                Both bits 1 V across, at which the symmetry test measures each member's wiring
                drops, its plates' leakage the current that they carry.
            """,
        ),
    },
    no_activity = "a capacitor array's DC bias fixture: no switching activity",
    tests = {
        "cutoff": test(
            measures = [response := bench().response],
            expect = [between(response.bandwidth, q("1 MHz"), q("1 GHz"), label = "cutoff")],
            doc = """
                The nominal RC cutoff of the array's 27 units against 1 kohm, before and after
                layout.
            """,
        ),
    },
)
