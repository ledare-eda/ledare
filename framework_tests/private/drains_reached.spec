# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "sinking": dc_state(
            testbench(bench().sinking, current = r().current),
            typical = True,
            doc = """
                The use's current into out, which the two drains sink through the one via that they
                share: what the electromigration check holds the via, the piece and the escapes to.
            """,
        ),
    },
    no_activity = "biased at DC: two current sinks, whose DC state carries their current",
    tests = {
        "supply_current": test(
            measures = [op := bench().op],
            expect = [
                within(
                    op.currents["VDD"],
                    q("100e-6 A"),
                    relative = 0.01,
                    label = "supply_current",
                    doc = "The supply delivers the current into out: a check of the circuit.",
                ),
            ],
            doc = "The fixture simulates, the two drains sinking the current into out.",
        ),
    },
)
