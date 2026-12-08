# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

load_cv2 = to(r().load * condition().vdd ** 2, "J")

spec(
    no_dc_state = "CMOS logic: no current at rest but leakage",
    no_activity = "layoutless child_forms specimen; circuit sign-off is checked on //blocks/buffer",
    tests = {
        "static_levels": test(
            conditions = corners() * temperatures(-40, 125) * supplies(0.9, 1.1),
            measures = [curve := bench().transfer_curve],
            expect = [
                at_most(curve.low, 0.05 * condition().vdd, label = "output_low"),
                at_least(curve.high, 0.95 * condition().vdd, label = "output_high"),
                between(
                    curve.threshold,
                    0.35 * condition().vdd,
                    0.65 * condition().vdd,
                    label = "switching_threshold",
                ),
                at_least(curve.gain, q("20 V/V"), label = "peak_gain"),
            ],
        ),
        "delay": test(
            conditions = corners(),
            measures = [delays := bench().propagation_delay, energy := bench().energy_per_cycle],
            expect = [
                at_most(delays.rising, r().max_delay, label = "rising_delay"),
                at_most(delays.falling, r().max_delay, label = "falling_delay"),
                at_least(energy.energy, load_cv2, label = "energy"),
                at_most(
                    energy.energy,
                    r().max_energy_per_load_cv2 * load_cv2,
                    label = "energy_budget",
                ),
            ],
        ),
        "dc_state": test(
            measures = [op := bench().dc_point],
            expect = [
                at_most(op.voltages["out"], 0.05 * condition().vdd, label = "dc_output_low"),
                at_least(op.voltages["mid"], 0.95 * condition().vdd, label = "dc_mid_high"),
            ],
        ),
        "driven_mismatch": test(
            measures = [delays := monte_carlo(bench().driven_delay, samples = 8)],
            expect = [
                at_most(mean(delays.rising), r().max_delay, label = "driven_rising_delay_mean"),
                at_most(mean(delays.falling), r().max_delay, label = "driven_falling_delay_mean"),
                at_most(
                    sigma(delays.rising),
                    0.25 * r().max_delay,
                    label = "driven_rising_delay_sigma",
                ),
                at_most(
                    sigma(delays.falling),
                    0.25 * r().max_delay,
                    label = "driven_falling_delay_sigma",
                ),
            ],
            doc = """
                Monte Carlo propagation delay on the cycling fixture whose driver chains four copies
                of the extracted first stage.
            """,
        ),
    },
)
