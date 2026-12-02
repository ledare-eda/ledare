# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the public API, a resistor alone",
    no_activity = "a fixture of the public API, a resistor alone",
    tests = {
        "current": test(
            measures = [nominal := bench().current],
            expect = [between(nominal.currents["VA"], q("50 uA"), q("150 uA"), label = "current")],
            doc = """
                The resistor's current at 1 V, about 96 uA, within a range wide enough that only a
                bench or a block that built another circuit falls outside it.
            """,
        ),
    },
)
