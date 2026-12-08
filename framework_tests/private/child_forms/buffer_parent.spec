# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "CMOS logic: no current at rest but leakage",
    no_activity = "test specimen exercising internal net probes inside an extracted child",
    tests = {
        "mid_probe": test(
            conditions = corners(),
            measures = [low := bench().op_low, high := bench().op_high],
            expect = [
                at_most(
                    low.voltages["out"],
                    r().max_low_fraction * condition().vdd,
                    label = "low_input_output_low",
                ),
                at_least(
                    low.voltages["XBUF.mid"],
                    r().min_high_fraction * condition().vdd,
                    label = "low_input_mid_high",
                ),
                at_least(
                    high.voltages["out"],
                    r().min_high_fraction * condition().vdd,
                    label = "high_input_output_high",
                ),
                at_most(
                    high.voltages["XBUF.mid"],
                    r().max_low_fraction * condition().vdd,
                    label = "high_input_mid_low",
                ),
            ],
            doc = """
                Verifies that internal net `mid` inside the extracted `buffer` child probes cleanly
                at both input states across corners.
            """,
        ),
    },
)
