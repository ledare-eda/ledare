# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

reference = condition().vdd / 2
gradient_budget = 0.1 * r().max_offset_3sigma_per_reference * reference
pvt = corners() * temperatures(-40, 27, 125)

spec(
    dc_states = {
        "follower": dc_state(
            bench().follower,
            typical = True,
            doc = """
                The follower of the reference that operating_point measures: where the symmetry test
                compares the drops in the wiring of the pair and the load.
            """,
        ),
    },
    no_activity = """
        biased at DC: an amplifier whose supply current is its bias, which its DC state carries
    """,
    no_steering = """
        the buffer of a DC reference: its inputs stay balanced, but for the array's brief kicks
    """,
    tests = {
        "frequency_response": test(
            conditions = pvt,
            measures = [dc_gain := bench().dc_gain, loop := bench().loop],
            expect = [
                at_least(amplitude_db(dc_gain.dc_gain), r().min_dc_gain, label = "dc_gain"),
                at_least(
                    loop.unity_gain_frequency,
                    r().min_unity_gain_frequency,
                    label = "unity_gain_frequency",
                ),
                at_least(loop.phase_margin, r().min_phase_margin, label = "phase_margin"),
            ],
            doc = """
                Open-loop gain, and the unity-gain frequency and phase margin of the loop, driving
                the load, as a follower of the reference, as the base OTA's spec measures them.
            """,
        ),
        "operating_point": test(
            conditions = pvt * supplies(0.9, 1.0, 1.1),
            measures = [
                supply_current := bench().supply_current,
                offset := bench().offset,
                nominal_offset := bench().nominal_offset,
            ],
            expect = [
                within(
                    supply_current.currents["VDD"],
                    p().bias_current * (1 + p().tail_ratio),
                    relative = 0.2,
                    label = "supply_current",
                ),
                at_most(
                    supply_current.currents["VDD"],
                    r().max_supply_current,
                    label = "supply_current_budget",
                ),
                within(
                    offset.offset,
                    q("0 V"),
                    absolute = r().max_systematic_offset,
                    label = "systematic_offset",
                ),
                within(
                    offset.offset - condition().supply_scale * nominal_offset.offset,
                    q("0 V"),
                    absolute = r().max_systematic_drift_per_reference * reference,
                    label = "systematic_drift",
                ),
            ],
            doc = """
                The supply current, and the offset without mismatch: its value, and how far it is
                from the part that the divider absorbs, its value at the nominal condition scaled
                with the supply.
            """,
        ),
        "output_swing": test(
            conditions = pvt,
            measures = [curve := bench().fine_transfer_curve],
            expect = [
                at_least(
                    curve.high,
                    (1 + r().min_output_range_per_reference) * reference,
                    label = "output_high",
                ),
                at_most(
                    curve.low,
                    (1 - r().min_output_range_per_reference) * reference,
                    label = "output_low",
                ),
            ],
            doc = """
                The output range over which the open-loop gain is at least half its peak, around the
                reference.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The area of the layout that the layout generator draws.",
        ),
        "offset": test(
            measures = [offsets := monte_carlo(bench().offset, samples = 100)],
            expect = [
                at_most(
                    3 * sigma(offsets.offset),
                    r().max_offset_3sigma_per_reference * reference,
                    label = "offset_3sigma",
                ),
                at_most(
                    abs(mean(offsets.offset)),
                    r().max_systematic_offset,
                    label = "offset_mean",
                ),
            ],
            doc = """
                Input-referred offset from device mismatch, over Monte Carlo samples at the nominal
                condition: enough to know the 3-sigma offset to about 7 %.
            """,
        ),
        "gradient": test(
            measures = [offsets := gradients(bench().offset)],
            expect = [
                at_most(
                    threshold_sensitivity(offsets.offset),
                    to(gradient_budget / process().threshold_gradient, "m"),
                    label = "offset_per_threshold_gradient",
                    doc = """
                        The quotient is in V/(V/m), which the limit states in m, by a factor of
                        exactly 1.
                    """,
                ),
                at_most(
                    current_factor_sensitivity(offsets.offset),
                    gradient_budget / process().current_factor_gradient,
                    label = "offset_per_current_factor_gradient",
                    doc = "The current factor's quotient is in V/(%/mm) as written.",
                ),
            ],
            doc = """
                Offset per unit of a linear gradient across the die, of threshold and of current
                factor, worst over its direction, NMOS and PMOS each with its own: what the pair's
                and the load's quads cancel, which Monte Carlo mismatch doesn't model. Each limit is
                gradient_budget, a tenth of the offset budget for mismatch, the share that every
                spec gives a gradient, over the gradient that the specs assume (blocks/process.py):
                32.2 um and 322 uV per %/mm on gf180mcuD, 17.6 um and 176 uV per %/mm on sky130A.
            """,
        ),
    },
)
