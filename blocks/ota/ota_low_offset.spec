# The spec of ota_low_offset, the five-transistor OTA sized for a low
# offset from mismatch, in the format of benches and specs
# (docs/bench_format.md), which reads ota.bench: ota_low_offset_spec.py's
# tests, which run until the runner reads this file and its reports hold
# the Python's figures (proposals/measurements.md, step 5).
#
# The OTA is a unity-gain buffer for the reference of a ratiometric 8-bit
# ADC, half the supply, condition.vdd / 2, which every limit that is a
# fraction of the reference multiplies, in parentheses, as the Python
# multiplies the reference that it computes first. See README.md.

spec(
    dc_states = {
        # The follower of the reference that operating_point measures:
        # where the symmetry test compares the drops in the wiring of the
        # pair and the load.
        "follower": dc_state("follower", typical = True),
    },
    no_activity = "biased at DC: an amplifier whose supply current is its bias, which its DC state carries",
    no_steering = "the buffer of a DC reference: its inputs stay balanced, but for the array's brief kicks",
    tests = {
        # Open-loop gain, and the unity-gain frequency and phase margin of
        # the loop, driving the load, as a follower of the reference, as the
        # base OTA's spec measures them.
        "frequency_response": test(
            conditions = corners() * temperatures(-40, 27, 125),
            measures = {"dc_gain": bench.dc_gain, "loop": bench.loop},
            expect = [
                at_least(dc_gain.dc_gain, requirements.min_dc_gain, label = "dc_gain"),
                at_least(
                    loop.unity_gain_frequency,
                    requirements.min_unity_gain_frequency,
                    label = "unity_gain_frequency",
                ),
                at_least(loop.phase_margin, requirements.min_phase_margin, label = "phase_margin"),
            ],
        ),
        # The supply current, and the offset without mismatch: its value,
        # and how far it is from the part that the divider absorbs, its
        # value at the nominal condition scaled with the supply.
        "operating_point": test(
            conditions = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1),
            measures = {
                "supply_current": bench.supply_current,
                "offset": bench.offset,
                "nominal_offset": bench.nominal_offset,
            },
            expect = [
                within_relative(
                    supply_current.currents["VDD"],
                    parameters.bias_current * (1 + parameters.tail_ratio),
                    0.2,
                    label = "supply_current",
                ),
                at_most(
                    supply_current.currents["VDD"],
                    requirements.max_supply_current,
                    label = "supply_current_budget",
                ),
                within(
                    offset.offset,
                    q("0 V"),
                    requirements.max_systematic_offset,
                    label = "systematic_offset",
                ),
                within(
                    offset.offset - condition.supply_scale * nominal_offset.offset,
                    q("0 V"),
                    requirements.max_systematic_drift_per_reference * (condition.vdd / 2),
                    label = "systematic_drift",
                ),
            ],
        ),
        # The output range over which the open-loop gain is at least half
        # its peak, around the reference.
        "output_swing": test(
            conditions = corners() * temperatures(-40, 27, 125),
            measures = {"curve": bench.fine_transfer_curve},
            expect = [
                at_least(
                    curve.high,
                    (1 + requirements.min_output_range_per_reference) * (condition.vdd / 2),
                    label = "output_high",
                ),
                at_most(
                    curve.low,
                    (1 - requirements.min_output_range_per_reference) * (condition.vdd / 2),
                    label = "output_low",
                ),
            ],
        ),
        # The area of the layout that the layout generator draws.
        "area": test(
            expect = [at_most(layout.area, requirements.max_area, label = "area")],
        ),
        # Input-referred offset from device mismatch, over Monte Carlo
        # samples at the nominal condition: enough to know the 3-sigma
        # offset to about 7 %.
        "offset": test(
            measures = {"offsets": monte_carlo(bench.offset, samples = 100)},
            expect = [
                at_most(
                    3 * sigma(offsets.offset),
                    requirements.max_offset_3sigma_per_reference * (condition.vdd / 2),
                    label = "offset_3sigma",
                ),
                at_most(
                    abs(mean(offsets.offset)),
                    requirements.max_systematic_offset,
                    label = "offset_mean",
                ),
            ],
        ),
        # Offset per unit of a linear gradient across the die, of threshold
        # and of current factor, worst over its direction, NMOS and PMOS
        # each with its own: what the pair's and the load's quads cancel,
        # which Monte Carlo mismatch doesn't model. Each limit is a tenth of
        # the offset budget for mismatch, the share that every spec gives a
        # gradient, over the gradient that the specs assume
        # (blocks/process.py): 32.2 um and 322 uV per %/mm on gf180mcuD,
        # 17.6 um and 176 uV per %/mm on sky130A.
        "gradient": test(
            measures = {"offsets": gradients(bench.offset)},
            expect = [
                # The quotient is in V/(V/m), which the limit states in m, as
                # ota_low_offset_spec.py does, by a factor of exactly 1; the
                # current factor's is in V/(%/mm) as written, as its is.
                at_most(
                    threshold_sensitivity(offsets.offset),
                    to(
                        0.1 * requirements.max_offset_3sigma_per_reference * (condition.vdd / 2)
                        / process.threshold_gradient,
                        "m",
                    ),
                    label = "offset_per_threshold_gradient",
                ),
                at_most(
                    current_factor_sensitivity(offsets.offset),
                    0.1 * requirements.max_offset_3sigma_per_reference * (condition.vdd / 2)
                    / process.current_factor_gradient,
                    label = "offset_per_current_factor_gradient",
                ),
            ],
        ),
    },
)
