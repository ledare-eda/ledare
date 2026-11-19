# The five-transistor OTA's spec in the format of benches and specs
# (docs/bench_format.md), which reads ota.bench: ota_spec.py's tests, which
# run until the runner reads this file and its reports hold the Python's
# figures (proposals/measurements.md, step 5). What a use requires, the
# load and the limits, are the requirements (requirements/<pdk>.txtpb).

spec(
    dc_states = {
        # The follower of half the supply that operating_point measures:
        # where the symmetry test compares the drops in the wiring of the
        # pair and the load.
        "follower": dc_state("follower", typical = True),
    },
    no_activity = "biased at DC: an amplifier whose supply current is its bias, which its DC state carries",
    no_steering = "a follower: its inputs are balanced but while it slews, both ways in turn, which on average puts its balanced current through each side, and no use states how often it slews",
    tests = {
        # Open-loop gain, and the unity-gain frequency and phase margin of
        # the loop, driving the load, as a follower of half the supply.
        "frequency_response": test(
            conditions = corners() * temperatures(-40, 27, 125),
            measures = {"dc_gain": bench.dc_gain, "loop": bench.loop},
            expect = [
                # The gain, measured in V/V, held to the requirement in dB.
                at_least(dc_gain.dc_gain, requirements.min_dc_gain, label = "dc_gain"),
                at_least(
                    loop.unity_gain_frequency,
                    requirements.min_unity_gain_frequency,
                    label = "unity_gain_frequency",
                ),
                at_least(loop.phase_margin, requirements.min_phase_margin, label = "phase_margin"),
            ],
        ),
        # The supply current, and the offset without mismatch.
        "operating_point": test(
            conditions = corners() * temperatures(-40, 27, 125),
            measures = {"supply_current": bench.supply_current, "offset": bench.offset},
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
            ],
        ),
        # The output range over which the open-loop gain is at least half
        # its peak.
        "output_swing": test(
            conditions = corners() * temperatures(-40, 27, 125),
            measures = {"curve": bench.transfer_curve},
            expect = [
                at_least(
                    curve.high,
                    requirements.min_output_high_per_supply * condition.vdd,
                    label = "output_high",
                ),
                at_most(
                    curve.low,
                    requirements.max_output_low_per_supply * condition.vdd,
                    label = "output_low",
                ),
            ],
        ),
        # The area of the layout that the layout generator draws.
        "area": test(
            expect = [at_most(layout.area, requirements.max_area, label = "area")],
        ),
        # Input-referred offset from device mismatch, over Monte Carlo
        # samples at the nominal condition.
        "offset": test(
            measures = {"offsets": monte_carlo(bench.offset, samples = 50)},
            expect = [
                at_most(
                    3 * sigma(offsets.offset),
                    requirements.max_offset_3sigma,
                    label = "offset_3sigma",
                ),
                at_most(
                    abs(mean(offsets.offset)),
                    requirements.max_systematic_offset,
                    label = "offset_mean",
                ),
            ],
        ),
    },
)
