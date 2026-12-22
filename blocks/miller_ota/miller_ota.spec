# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)
idle = (r().lowest_output_per_supply + r().highest_output_per_supply) / 2 * condition().vdd
full_scale = (r().highest_output_per_supply - r().lowest_output_per_supply) * condition().vdd
accuracy = 2 ** -(r().converter_bits + 1)
beta = r().feedback_capacitance / (r().sampling_capacitance + r().feedback_capacitance)
slewing_fraction = 0.4
min_dc_gain = amplitude_db(0.5 / (accuracy * beta))
min_unity_gain_frequency = to(
    ln(1 / accuracy) / (2 * pi() * beta * (1 - slewing_fraction) * r().max_settling_time),
    "Hz",
)
min_slew_rate = to(full_scale / (slewing_fraction * r().max_settling_time), "V/s")
phase = r().max_settling_time

spec(
    dc_states = {
        "idle": dc_state(
            testbench(bench().follower, output_level = idle),
            typical = True,
            doc = """
                The output where it idles, as the operating point's and the offset's tests simulate
                the stage: where the symmetry test compares the drops in the wiring of its matched
                groups.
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
                The stage stepping across its output's range every phase, up and down in turn, as
                the slewing test steps it, without pause: two periods of two phases, the first from
                the initial operating point, in steps of a 200th of a phase, as the folded cascode's
                activity. While it slews, the tail runs through one side of the input pair, each
                side in turn, and the output's branch carries what charges the load, which no DC
                state has. The PDK's limits hold a current by its average over the period, which
                each side's slewing both ways in turn keeps near its balanced current, and on
                sky130A by its RMS too, so this, not a state with the inputs held apart, is what the
                use wears: held apart, open loop, a loop saturated for good, which the stage's input
                range keeps it from, puts twice its balanced current through the mirror's diode
                side, x, for good, where over this period it carries a twentieth more (README.md,
                "Electromigration").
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
                        The gain, measured in V/V, held to its least in dB as a ratio of amplitudes,
                        which its report records: the stage's static error is 1 / (A beta) of the
                        output's distance from where the amplifier idles, at most half the full
                        scale over A beta, within half an LSB where the gain is at least 0.5 /
                        (accuracy beta), 54.2 dB, a limit in dB, as a use would state it. The
                        feedback factor, a ratio of capacitances, is a number, as like units cancel.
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
                        an allocation, the block's own, not a requirement of the stage, so the
                        slewing test measures what the two stand for, the settling in the stage
                        itself.
                    """,
                ),
                at_least(open_loop.phase_margin, r().min_phase_margin, label = "phase_margin"),
            ],
            doc = """
                Open-loop gain, unity-gain frequency and phase margin, driving the load, with the
                output where it idles.
            """,
        ),
        "operating_point": test(
            conditions = pvt,
            measures = [op := bench().operating_point, offset := bench().offset],
            expect = [
                within(
                    op.currents["VDD"],
                    p().bias_current * (1 + p().tail_ratio + p().source_ratio),
                    relative = 0.2,
                    label = "supply_current",
                    doc = """
                        The bias current, out of M8, and its copies in the tail, M5, and the second
                        stage's source, M7, unless one is starved of voltage.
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
            doc = "The supply current, and the offset without mismatch.",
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
                The open-loop gain and the phase margin at the ends of the output's range, where the
                stage settles to after a step across it, as the frequency response's test checks
                them where it idles: each end's its own measurement, low then high, in the order
                that each's dict is written in.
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
                        Across the full scale in slewing's share of the settling time, a fraction of
                        0.4.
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
                The stage's output steps across its range and back: it slews across the full scale
                in its share of the phase, and settles within half an LSB in the phase.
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
                nominal condition, with the output where it idles.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The layout's area.",
        ),
    },
)
