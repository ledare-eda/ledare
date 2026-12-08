# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "CMOS logic: no current at rest but leakage",
    no_activity = """
        3-level child_forms specimen exercising nested schematic and shared extracted children
    """,
    tests = {
        "mid_probe": test(
            conditions = corners(),
            measures = [low := bench().op_low, high := bench().op_high],
            expect = [
                at_least(
                    low.voltages["XBUF.mid"],
                    r().min_high_fraction * condition().vdd,
                    label = "low_input_mid_high",
                ),
                at_most(
                    low.voltages["n1"],
                    r().max_low_fraction * condition().vdd,
                    label = "low_input_n1_low",
                ),
                at_least(
                    low.voltages["out"],
                    r().min_high_fraction * condition().vdd,
                    label = "low_input_output_high",
                ),
                at_most(
                    high.voltages["XBUF.mid"],
                    r().max_low_fraction * condition().vdd,
                    label = "high_input_mid_low",
                ),
                at_least(
                    high.voltages["n1"],
                    r().min_high_fraction * condition().vdd,
                    label = "high_input_n1_high",
                ),
                at_most(
                    high.voltages["out"],
                    r().max_low_fraction * condition().vdd,
                    label = "high_input_output_low",
                ),
            ],
            doc = """
                Verifies that internal net `XBUF.mid` (inside the spliced schematic buffer child)
                and intermediate net `n1` probe cleanly across corners.
            """,
        ),
        "chain_mismatch": test(
            measures = [delays := monte_carlo(bench().delay, samples = 8)],
            expect = [
                at_most(mean(delays.rising), r().max_delay, label = "chain_rising_delay_mean"),
                at_most(mean(delays.falling), r().max_delay, label = "chain_falling_delay_mean"),
                at_most(
                    sigma(delays.rising),
                    0.25 * r().max_delay,
                    label = "chain_rising_delay_sigma",
                ),
                at_most(
                    sigma(delays.falling),
                    0.25 * r().max_delay,
                    label = "chain_falling_delay_sigma",
                ),
            ],
            doc = """
                Monte Carlo propagation delay across the 3-level chain, where the deduplicated
                extracted inverter module is placed twice (`XBUF.X1` and `XINV`).
            """,
        ),
    },
)
