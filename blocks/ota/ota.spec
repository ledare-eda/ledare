# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125)

spec(
    dc_states = {
        "follower": dc_state(
            bench().follower,
            typical = True,
            doc = """
                The follower of half the supply that operating_point measures: where the symmetry
                test compares the drops in the wiring of the pair and the load.
            """,
        ),
    },
    no_activity = """
        biased at DC: an amplifier whose supply current is its bias, which its DC state carries
    """,
    no_steering = """
        a follower: its inputs are balanced but while it slews, both ways in turn, which on average
        puts its balanced current through each side, and no use states how often it slews
    """,
    tests = {
        "frequency_response": test(
            conditions = pvt,
            measures = [dc_gain := bench().dc_gain, loop := bench().loop],
            expect = [
                at_least(
                    amplitude_db(dc_gain.dc_gain),
                    r().min_dc_gain,
                    label = "dc_gain",
                    doc = "The gain in V/V, a ratio of amplitudes, held to the requirement in dB.",
                ),
                at_least(
                    loop.unity_gain_frequency,
                    r().min_unity_gain_frequency,
                    label = "unity_gain_frequency",
                ),
                at_least(loop.phase_margin, r().min_phase_margin, label = "phase_margin"),
            ],
            doc = """
                Open-loop gain, and the unity-gain frequency and phase margin of the loop, driving
                the load, as a follower of half the supply.
            """,
        ),
        "operating_point": test(
            conditions = pvt,
            measures = [supply_current := bench().supply_current, offset := bench().offset],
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
            ],
            doc = "The supply current, and the offset without mismatch.",
        ),
        "output_swing": test(
            conditions = pvt,
            measures = [curve := bench().transfer_curve],
            expect = [
                at_least(
                    curve.high,
                    r().min_output_high_per_supply * condition().vdd,
                    label = "output_high",
                ),
                at_most(
                    curve.low,
                    r().max_output_low_per_supply * condition().vdd,
                    label = "output_low",
                ),
            ],
            doc = "The output range over which the open-loop gain is at least half its peak.",
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The area of the layout that the layout generator draws.",
        ),
        "offset": test(
            measures = [offsets := monte_carlo(bench().offset, samples = 50)],
            expect = [
                at_most(3 * sigma(offsets.offset), r().max_offset_3sigma, label = "offset_3sigma"),
                at_most(
                    abs(mean(offsets.offset)),
                    r().max_systematic_offset,
                    label = "offset_mean",
                ),
            ],
            doc = """
                Input-referred offset from device mismatch, over Monte Carlo samples at the nominal
                condition.
            """,
        ),
        "noise": test(
            conditions = pvt,
            measures = [noise := bench().noise],
            expect = [at_most(noise.output_noise, r().max_output_noise, label = "output_noise")],
            doc = "The rms noise that the follower in use leaves on its load.",
        ),
    },
)
