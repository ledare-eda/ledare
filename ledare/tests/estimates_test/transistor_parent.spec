# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a test block, whose one bench holds its gate",
    no_activity = "a test block, which no bench drives",
    tests = {
        "gate": test(
            measures = [gate := bench().gate],
            expect = [
                at_most(abs(gate.currents["VG"]), q("1 uA"), label = "gate_current"),
            ],
            doc = """
                The gate draws no more than a leakage at 1 V: a test that reads no layout, as the
                block has none, so that its spec checks plan.
            """,
        ),
    },
)
