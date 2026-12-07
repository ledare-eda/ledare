# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)
common_mode = r().common_mode_per_supply * condition().vdd
full_scale = (r().highest_output_per_supply - r().lowest_output_per_supply) * condition().vdd
accuracy = 2 ** -(r().converter_bits + 1)
beta = r().feedback_capacitance / (r().sampling_capacitance + r().feedback_capacitance) / q("1 F/F")
slewing_fraction = 0.4
min_dc_gain = to(q("1 V/V") * (0.5 / (accuracy * beta)), "dB")
min_unity_gain_frequency = to(
    ln(1 / accuracy) / (2 * pi() * beta * (1 - slewing_fraction) * r().max_settling_time),
    "Hz",
)
min_slew_rate = to(full_scale / (slewing_fraction * r().max_settling_time), "V/s")
phase = r().max_settling_time

spec(
    dc_states = {
        "idle": dc_state(
            testbench(bench().follower, output_level = q("0 V")),
            typical = True,
            doc = """
                The outputs where they idle, as the operating point's and the offset's tests
                simulate the amplifier: where the symmetry test compares the drops in the wiring of
                its matched groups, once the block has a layout.
            """,
        ),
    },
    activities = {
        "slewing": activity(
            bench().stepping,
            stop = phase / 2 + 2 * 2 * phase,
            step = phase * (1 / 200),
            max_step = phase * (1 / 200),
            period = 2 * phase,
            steered = ["inp", "inn"],
            doc = """
                The stage stepping across its outputs' range every phase, up and down in turn, as
                the slewing test steps it, without pause: two periods of two phases, the first from
                the initial operating point, in steps of a 200th of a phase, as the Miller OTA's
                activity. While it slews, the tail runs through one side of the input pair, each
                side in turn, and each second stage carries what charges its load, which no DC state
                has.
            """,
        ),
    },
    tests = {
        "frequency_response": test(
            conditions = pvt * passive_corners(),
            measures = [open_loop := bench().open_loop],
            expect = [
                at_least(
                    open_loop.dc_gain,
                    min_dc_gain,
                    label = "dc_gain",
                    doc = """
                        The differential gain, in V/V, held to its least in dB: the stage's static
                        error is 1 / (A beta) of the outputs' difference from where they idle, at
                        most half the full scale over A beta, within half an LSB where the gain is
                        at least 0.5 / (accuracy beta), 54.2 dB.
                    """,
                ),
                at_least(
                    open_loop.unity_gain_frequency,
                    min_unity_gain_frequency,
                    label = "unity_gain_frequency",
                    doc = """
                        Settling linearly to half an LSB takes ln(2^9) = 6.2 time constants of the
                        closed loop, 1 / (2 pi beta f_u): in the 30 ns that slewing leaves of the
                        settling time, f_u is at least 66.2 MHz. The split of the settling time is
                        the block's own allocation, as the Miller OTA's, so the slewing test
                        measures the settling in the stage itself.
                    """,
                ),
                at_least(open_loop.phase_margin, r().min_phase_margin, label = "phase_margin"),
            ],
            doc = """
                Differential open-loop gain, unity-gain frequency and phase margin, driving the
                loads, with the outputs where they idle.
            """,
        ),
        "operating_point": test(
            conditions = pvt,
            measures = [op := bench().operating_point, offset := bench().offset],
            expect = [
                within_relative(
                    op.currents["VDD"],
                    p().bias_current
                    * (2 + 2 * p().load_ratio + 2 * p().source_ratio + p().cmfb_ratio),
                    0.2,
                    label = "supply_current",
                    doc = """
                        The bias current, out of M8 and its copy M9, the tail's, which the loads
                        sink, `load_ratio` units each, the second stages' sources, and the CMFB
                        amplifier's tail, unless one is starved of voltage.
                    """,
                ),
                at_most(
                    op.currents["VDD"],
                    r().max_supply_current,
                    label = "supply_current_budget",
                ),
                within(
                    offset.offset,
                    q("0 V"),
                    r().max_systematic_offset_per_full_scale * full_scale,
                    label = "systematic_offset",
                ),
                within(
                    (op.voltages["outp"] + op.voltages["outn"]) / 2,
                    common_mode,
                    r().max_common_mode_error,
                    label = "common_mode",
                    doc = "The outputs' common mode, held at vcm by the CMFB loop.",
                ),
            ],
            doc = "The supply current, the offset without mismatch, and the outputs' common mode.",
        ),
        "output_swing": test(
            conditions = pvt * passive_corners(),
            measures = [low := bench().open_loop_low, high := bench().open_loop_high],
            expect = [
                at_least(
                    each({"low": low.dc_gain, "high": high.dc_gain}),
                    min_dc_gain,
                    label = "dc_gain_at_output_{}",
                ),
                at_least(
                    each({"low": low.phase_margin, "high": high.phase_margin}),
                    r().min_phase_margin,
                    label = "phase_margin_at_output_{}",
                ),
            ],
            doc = """
                The differential gain and phase margin at the ends of the full scale, each output a
                quarter of it from vcm, where the stage settles to after a step across it: each
                end's its own measurement, low then high.
            """,
        ),
        "slewing": test(
            conditions = pvt * passive_corners(),
            measures = [step := bench().step],
            expect = [
                at_least(
                    step.slew_rising,
                    min_slew_rate,
                    label = "slew_rate_rising",
                    doc = """
                        The outputs' difference across the full scale in slewing's share of the
                        settling time, a fraction of 0.4.
                    """,
                ),
                at_least(step.slew_falling, min_slew_rate, label = "slew_rate_falling"),
                at_most(
                    step.settling_rising,
                    r().max_settling_time,
                    label = "settling_time_rising",
                ),
                at_most(
                    step.settling_falling,
                    r().max_settling_time,
                    label = "settling_time_falling",
                ),
            ],
            doc = """
                The outputs' difference steps across the full scale and back: it slews across it in
                its share of the phase, and settles within half an LSB in the phase.
            """,
        ),
        "common_mode_loop": test(
            conditions = pvt * passive_corners(),
            measures = [cm := bench().common_mode_step],
            expect = [
                at_most(
                    cm.settling_rising,
                    r().max_settling_time,
                    label = "common_mode_settling_rising",
                ),
                at_most(
                    cm.settling_falling,
                    r().max_settling_time,
                    label = "common_mode_settling_falling",
                ),
            ],
            doc = """
                The CMFB loop's stability, as the stage's use tests it: the outputs' common mode,
                which the second stages' slewing pulls away from vcm, settles within half an LSB of
                the full scale in the phase, each way, as the outputs' difference does. A loop that
                rang, or was slow, would not. The spec doesn't measure the loop's phase margin,
                because LoopGain reads a net of its fixture and this loop is closed inside the
                block, through `cm`, which no fixture reaches. Through `vcm`, the nearest net, hand
                simulations at tt and 27 C gave 43.6 dB at DC and 68.0 degrees on gf180mcuD where
                the loop broken at M11's gate has 78.6 dB and 72.4 degrees (README.md, "Spec").
            """,
        ),
        "offset": test(
            measures = [
                offsets := monte_carlo(bench().offset, samples = 50),
                ops := monte_carlo(bench().operating_point, samples = 50),
            ],
            expect = [
                at_most(
                    3 * sigma(offsets.offset),
                    r().max_offset_3sigma_per_full_scale * full_scale,
                    label = "offset_3sigma",
                ),
                at_most(
                    abs(mean(offsets.offset)),
                    r().max_systematic_offset_per_full_scale * full_scale,
                    label = "offset_mean",
                    doc = """
                        The samples' mean is the offset without mismatch, which its 95 % bound holds
                        to the systematic offset's limit.
                    """,
                ),
                at_most(
                    3 * sigma((ops.voltages["outp"] + ops.voltages["outn"]) / 2),
                    r().max_common_mode_error,
                    label = "common_mode_3sigma",
                    doc = """
                        The outputs' common mode from mismatch: the CMFB pair's offset, and the
                        sense's, which the loop refers to its outputs.
                    """,
                ),
            ],
            doc = """
                Input-referred offset and the outputs' common mode from device mismatch, over 50
                Monte Carlo samples at the nominal condition, with the outputs where they idle.
            """,
        ),
    },
)
