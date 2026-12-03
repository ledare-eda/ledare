# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of a variant's own verification, a resistor alone",
    no_activity = "a fixture of a variant's own verification, a resistor alone",
    tests = {
        "nominal": test(
            measures = [nominal := bench().current],
            expect = [at_least(abs(nominal.currents["VA"]), q("1 nA"), label = "current")],
            doc = """
                The resistor's nominal current, which flows: a spec of its own test, in place of the
                resistor's `spread`, which a variant's own verification runs (`verification`), with
                no Monte Carlo sample, so that no estimate rests on it.
            """,
        ),
    },
)
