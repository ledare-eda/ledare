# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the public API, a follower in a loop of ideal elements",
    no_activity = "a fixture of the public API, a follower in a loop of ideal elements",
    tests = {
        "loop": test(
            measures = [loop := bench().loop],
            expect = [
                within(
                    loop.unity_gain_frequency,
                    q("95.389 MHz"),
                    absolute = q("0.01 MHz"),
                    label = "crossover",
                ),
                within(
                    loop.phase_margin,
                    q("59.118 deg"),
                    absolute = q("0.01 deg"),
                    label = "margin",
                ),
            ],
            doc = """
                The loop's crossover and phase margin at M1's gate, held to what the type reads of
                the same loop in its own test, 95.389 MHz and 59.118 degrees
                (ledare/spec/measurements/library/broken_loop_gain_test.py), through the runner's
                planning, the simulation and the report.
            """,
        ),
    },
)
