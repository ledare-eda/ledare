# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)
postlayout_transient = (
    corners("tt") * temperatures(27) * supplies(1.0) * passive_corners("tt")
    + corners("ss", "fs") * temperatures(-40, 125) * supplies(0.9)
    * passive_corners("hh", "hl", "lh")
    + corners("ff", "sf") * temperatures(-40, 125) * supplies(1.1)
    * passive_corners("ll", "hl", "lh")
)
full_scale = (r().highest_output_per_supply - r().lowest_output_per_supply) * condition().vdd
output_low = -full_scale / 2
output_high = full_scale / 2
accuracy = 2 ** -(r().converter_bits + 1)
beta = r().feedback_capacitance / (r().sampling_capacitance + r().feedback_capacitance)
slewing_fraction = 0.4
min_dc_gain = amplitude_db(1 / (accuracy * beta))
min_unity_gain_frequency = to(
    ln(1 / accuracy) / (2 * pi() * beta * (1 - slewing_fraction) * r().max_settling_time),
    "Hz",
)
min_slew_rate = to(full_scale / 2 / (slewing_fraction * r().max_settling_time), "V/s")
lowest_pin = r().lowest_output_per_supply * condition().vdd + r().max_output_3sigma
highest_pin = r().highest_output_per_supply * condition().vdd - r().max_output_3sigma
phase = r().max_settling_time

spec(
    dc_states = {
        "idle": dc_state(
            testbench(bench().follower, output_level = q("0 V"), feedback = q("1 V/V")),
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
            steered = [port("inp"), port("inn")],
            doc = """
                The stage stepping every phase from the reset to the full scale's end and back,
                without pause, as its use steps it at most: two periods of two phases, the first
                from the initial operating point, in steps of a 200th of a phase, as the Miller
                OTA's activity. Each step is a phase from the reset's, half the full scale, as the
                slewing test's: while it slews, the tail runs through one side of the input pair,
                each side in turn, and each second stage carries what charges its load, which no DC
                state has; and each step kicks a summing node below its level, as the stage's plates
                do, which the voltages check reads (README.md, "The summing nodes' excursion").
            """,
        ),
    },
    tests = {
        "frequency_response": test(
            conditions = pvt * passive_corners(),
            measures = [open_loop := bench().open_loop],
            expect = [
                at_least(
                    amplitude_db(open_loop.dc_gain),
                    min_dc_gain,
                    label = "dc_gain",
                    doc = """
                        The differential gain, measured in V/V, held to its least in dB as a ratio
                        of amplitudes: from the reset, the stage's static error is 1 / (A beta) of
                        the outputs' step, at most half the full scale, within half of half an LSB,
                        the settling test's share for it, where the gain is at least 1 / (accuracy
                        beta), 60.2 dB. The settling test measures the error itself, with the input
                        pair's capacitance in beta.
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
                        the block's own allocation, as the Miller OTA's, so the settling test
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
                within(
                    op.currents["VDD"],
                    p().bias_current
                    * (2 + 2 * p().load_ratio + 2 * p().source_ratio + p().cmfb_ratio),
                    relative = 0.2,
                    label = "supply_current",
                    doc = """
                        The bias current, out of M8 and its copy M9, the tail's, which the loads
                        sink, `load_ratio` units each, the second stages' sources, and the CMFB
                        amplifier's tail, unless one is starved of voltage: a tail that couldn't
                        give the loads' current, which left the outputs at the supply at fs (slow
                        PMOS), -40 C and 0.9 of the supply on sky130A once (README.md, "Sizing"),
                        fails it.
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
                    absolute = r().max_systematic_offset_per_full_scale * full_scale,
                    label = "systematic_offset",
                ),
            ],
            doc = "The supply current and the offset without mismatch.",
        ),
        "output_swing": test(
            conditions = pvt * passive_corners(),
            measures = [low := bench().open_loop_low, high := bench().open_loop_high],
            expect = [
                at_least(
                    each({"low": amplitude_db(low.dc_gain), "high": amplitude_db(high.dc_gain)}),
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
                quarter of it from vcm: each end's its own measurement, low then high.
            """,
        ),
        "output_range": test(
            conditions = pvt,
            measures = [
                lows := monte_carlo(bench().operating_point_low, samples = 50),
                highs := monte_carlo(bench().operating_point_high, samples = 50),
            ],
            expect = [
                between(
                    each(
                        {
                            "outp_at_output_low": mean(lows.voltages["outp"]),
                            "outn_at_output_low": mean(lows.voltages["outn"]),
                            "outp_at_output_high": mean(highs.voltages["outp"]),
                            "outn_at_output_high": mean(highs.voltages["outn"]),
                        },
                    ),
                    lowest_pin,
                    highest_pin,
                    label = "{}_mean",
                    doc = """
                        Each output's mean over the samples within the stage's range, which the DAC
                        that samples it takes, less the spread's allocation: the mean's allocation,
                        which the common mode's error, the gain's error and mismatch's shift of the
                        mean take.
                    """,
                ),
                at_most(
                    each(
                        {
                            "outp_at_output_low": 3 * sigma(lows.voltages["outp"]),
                            "outn_at_output_low": 3 * sigma(lows.voltages["outn"]),
                            "outp_at_output_high": 3 * sigma(highs.voltages["outp"]),
                            "outn_at_output_high": 3 * sigma(highs.voltages["outn"]),
                        },
                    ),
                    r().max_output_3sigma,
                    label = "{}_3sigma",
                    doc = """
                        Each output's spread from mismatch, at 3 sigma, within the spread's
                        allocation: the common mode's, from the CMFB pair's offset and the sense's,
                        with the output's half of the outputs' difference's, the offset that the
                        stage's noise gain multiplies.
                    """,
                ),
            ],
            doc = """
                Each output at each end of the full scale, where the common mode's error and the
                outputs' swing together reach furthest towards the stage's range's ends, over 50
                Monte Carlo samples at every condition, through the stage's feedback factor, as at
                the end of its amplifying phase. The range less the spread's allocation is the
                mean's, and the allocation is the spread's, each held to its own limit (a mean and a
                spread are never held to their sum in one): together they keep each output within
                the range at 3 sigma.
            """,
        ),
        "slewing": test(
            conditions = pvt * passive_corners(),
            measures = [up := bench().step_up, down := bench().step_down],
            after_layout = after_layout(
                conditions = postlayout_transient,
                pdks = ["sky130A"],
                why = """
                    On sky130A's extracted netlist, full 225-condition transients exceed the
                    post-layout budget. Post-layout checks nominal plus skewed extreme PVT and
                    passive corners (including hl/lh for nulling-zero shifts) while
                    frequency_response and output_swing check all 225 conditions in AC after layout.
                """,
            ),
            expect = [
                at_least(
                    each({"up": up.slew_rising, "down": down.slew_rising}),
                    min_slew_rate,
                    label = "slew_rate_{}",
                    doc = """
                        From the reset to the full scale's end, half the full scale, in slewing's
                        share of the settling time, a fraction of 0.4.
                    """,
                ),
                at_most(
                    each({"up": up.settling_rising, "down": down.settling_rising}),
                    r().max_settling_time,
                    label = "settling_time_{}",
                    doc = """
                        Within half of half an LSB of where the outputs' difference ends, from the
                        settling time on.
                    """,
                ),
                within(
                    up.high,
                    output_high,
                    absolute = accuracy * full_scale / 2,
                    label = "end_up",
                    doc = """
                        Where the outputs' difference ends, at the bench's reference time, two
                        settling times after the step, where the type reads it, within the other
                        half of half an LSB of the full scale's end: the static error of the gain,
                        with the input pair's capacitance in the feedback factor. With the settling
                        within the first half of where it ends from the settling time on, the
                        outputs' difference at the sampling instant is within half an LSB of the
                        full scale's end.
                    """,
                ),
                within(
                    down.high,
                    output_low,
                    absolute = accuracy * full_scale / 2,
                    label = "end_down",
                ),
            ],
            doc = """
                The amplifying phase from the reset, the outputs where they idle, to each end of the
                full scale, as the stage steps its outputs at most in its use: each step's slew
                rate, its settling, and where it ends, so that at the sampling instant, the settling
                time after the step, the outputs' difference is within half an LSB of the full
                scale's end.
            """,
        ),
        "common_mode_loop": test(
            conditions = pvt * passive_corners(),
            measures = [down := bench().kick_down, up := bench().kick_up],
            after_layout = after_layout(
                conditions = postlayout_transient,
                pdks = ["sky130A"],
                why = """
                    On sky130A's extracted netlist, full 225-condition transients exceed the
                    post-layout budget. Post-layout checks nominal plus skewed extreme PVT and
                    passive corners (including hl/lh for nulling-zero shifts) while
                    frequency_response and output_swing check all 225 conditions in AC after layout.
                """,
            ),
            expect = [
                at_most(
                    each({"down": down.settling_rising, "up": up.settling_rising}),
                    r().max_settling_time,
                    label = "common_mode_settling_{}",
                ),
                within(
                    down.high,
                    down.low,
                    absolute = accuracy * full_scale / 2,
                    label = "common_mode_recovery_down",
                    doc = """
                        Where the common mode ends, at the bench's reference time, within the other
                        half of half an LSB of the full scale of where it stood before the kick, the
                        operating point that the loop holds without one, which the kick doesn't
                        move. With the settling within the first half of where it ends from the
                        settling time on, the common mode stays within half an LSB of where it stood
                        from then.
                    """,
                ),
                within(
                    up.high,
                    up.low,
                    absolute = accuracy * full_scale / 2,
                    label = "common_mode_recovery_up",
                ),
            ],
            doc = """
                The common mode's return after a disturbance of the common mode alone: a kick of
                both outputs the same way, a plate's step through a quarter of each one's load, each
                way, as the DAC's switching kicks its arrays. From the settling time on, the common
                mode stays within half an LSB of the full scale of where it stood. A loop that rang,
                or was slow, would not, and neither would a tail that slewed too long. It is a
                requirement of its own, beside common_mode_loop_gain: a phase margin bounds neither
                the large signal's settling nor M16's current while it slews.
            """,
        ),
        "common_mode_loop_gain": test(
            conditions = pvt * passive_corners(),
            measures = [cmfb := bench().cmfb_loop],
            expect = [
                at_least(
                    cmfb.phase_margin,
                    r().min_phase_margin,
                    label = "common_mode_phase_margin",
                    doc = """
                        Held to min_phase_margin, which SAR_ADC states for the stage's amplifier at
                        unity feedback. Holding the CMFB loop, a loop inside the block, to the same
                        figure is fd_ota's own choice; common_mode_loop checks the common mode's
                        settling separately.
                    """,
                ),
            ],
            doc = """
                The CMFB loop's phase margin, broken at the CMFB pair's gate on cm, with the outputs
                where they idle, at every MOSFET and passive corner, temperature and supply, as
                frequency_response reads the differential loop's.
            """,
        ),
        "offset": test(
            measures = [offsets := monte_carlo(bench().offset, samples = 50)],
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
            ],
            doc = """
                Input-referred offset from device mismatch, over 50 Monte Carlo samples at the
                nominal condition, with the outputs where they idle.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The layout's area.",
        ),
    },
)
