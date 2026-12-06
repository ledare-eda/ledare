# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the tests', a gate whose driven activities alone they read",
    activities = {
        "cycling_a": activity(
            bench().through_a,
            stop = q("20e-9 s"),
            step = q("1e-12 s"),
            max_step = q("5e-12 s"),
            period = q("10e-9 s"),
            doc = "The input a cycling, driven by copies of the gate chained through a.",
        ),
        "cycling_b": activity(
            bench().through_b,
            stop = q("20e-9 s"),
            step = q("1e-12 s"),
            max_step = q("5e-12 s"),
            period = q("10e-9 s"),
            doc = "The input b cycling, driven by copies of the gate chained through b.",
        ),
    },
    tests = {
        "driven": test(
            measures = [through_a := bench().delay_a, through_b := bench().delay_b],
            expect = [
                between(
                    each({"a": through_a.rising, "b": through_b.rising}),
                    q("1e-12 s"),
                    q("1e-9 s"),
                    label = "rising_delay_{}",
                ),
                between(
                    each({"a": through_a.falling, "b": through_b.falling}),
                    q("1e-12 s"),
                    q("1e-9 s"),
                    label = "falling_delay_{}",
                ),
            ],
            doc = """
                The gate's output follows each input's edges where copies of the gate drive it, the
                source's edge through four of them: a chain whose copies' other input were left
                unheld, or held where it decides y, would pass no edge, and the gate would have no
                delay to time.
            """,
        ),
    },
)
