# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "on": dc_state(
            bench().pulled,
            typical = True,
            doc = "Every transistor conducts, its gate at a third of the supply.",
        ),
    },
    no_activity = """
        biased at DC: a fixture of transistors in parallel, whose DC state carries its current
    """,
    tests = {
        "current": test(
            measures = [on := bench().on],
            expect = [between(on.currents["VY"], q("0.1e-6 A"), q("10e-3 A"), label = "current")],
            doc = """
                What the transistors sink, before and after layout; the bounds are loose, as what is
                tested is that each extracted finger is found.
            """,
        ),
    },
)
