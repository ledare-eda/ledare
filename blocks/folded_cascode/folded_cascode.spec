# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)
idle = (r().lowest_output_per_supply + r().highest_output_per_supply) / 2 * condition().vdd
full_scale = (r().highest_output_per_supply - r().lowest_output_per_supply) * condition().vdd
accuracy = 2 ** -(r().converter_bits + 1)
beta = r().feedback_capacitance / (r().sampling_capacitance + r().feedback_capacitance)
min_dc_gain = amplitude_db(0.5 / (accuracy * beta))
min_unity_gain_frequency = to(ln(1 / accuracy) / (2 * pi() * beta * r().max_settling_time), "Hz")
gradient_budget = 0.1 * r().max_offset_3sigma_per_full_scale * full_scale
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
                the settling test steps it, without pause: two periods of two phases, the first from
                the initial operating point, in steps of a 200th of a phase, whose figures were
                within 0.01 of a 1000th's. While it slews, the tail runs through one side of the
                input pair, each side in turn, and the output's branch carries what charges the
                load, which no DC state has. The PDK's limits hold a current by its average over the
                period, which each side's slewing both ways in turn keeps at its balanced current,
                so this, not a state with the inputs held apart, is what the use wears: held apart,
                open loop, a loop saturated for good, which the stage's input range keeps it from,
                puts 1.30 of the limit through the mirror's side's via2 cuts (f1, p1 and x), which
                carry 0.62 of it over this period (README.md, Electromigration).
            """,
        ),
    },
    tests = {
        "frequency_response": test(
            conditions = pvt,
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
                        (accuracy beta), 54.2 dB. The feedback factor, a ratio of capacitances, is a
                        number, as like units cancel.
                    """,
                ),
                at_least(
                    open_loop.unity_gain_frequency,
                    min_unity_gain_frequency,
                    label = "unity_gain_frequency",
                    doc = """
                        Settling linearly to half an LSB takes ln(2^9) = 6.2 time constants of the
                        closed loop, 1 / (2 pi beta f_u): with the whole settling time for it, f_u
                        is at least 39.7 MHz. The settling test measures the stage itself.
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
                    p().bias_current * (2 * p().sink_ratio + 4),
                    relative = 0.2,
                    label = "supply_current",
                    doc = """
                        The sinks, and three bias branches besides the bias current's own, copies of
                        the bias current's diode, unless one is starved of voltage.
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
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The area of the layout that the layout generator draws.",
        ),
        "output_swing": test(
            conditions = pvt,
            measures = [low := bench().open_loop_low, high := bench().open_loop_high],
            expect = [
                at_least(amplitude_db(low.dc_gain), min_dc_gain, label = "dc_gain_at_output_low"),
                at_least(amplitude_db(high.dc_gain), min_dc_gain, label = "dc_gain_at_output_high"),
            ],
            doc = "The open-loop gain at the ends of the output's range.",
        ),
        "settling": test(
            conditions = pvt,
            measures = [stage := bench().settling],
            expect = [
                at_most(
                    stage.settling_rising,
                    r().max_settling_time,
                    label = "settling_time_rising",
                ),
                at_most(
                    stage.settling_falling,
                    r().max_settling_time,
                    label = "settling_time_falling",
                ),
            ],
            doc = """
                The stage's output steps across its range and back, and settles within half an LSB
                in the settling time.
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
        "gradient": test(
            measures = [cases := gradients(bench().offset)],
            expect = [
                at_most(
                    threshold_sensitivity(cases.offset),
                    to(gradient_budget / process().threshold_gradient, "m"),
                    label = "offset_per_threshold_gradient",
                    doc = "The quotient is in V/(V/m), which the limit states in m.",
                ),
                at_most(
                    current_factor_sensitivity(cases.offset),
                    gradient_budget / process().current_factor_gradient,
                    label = "offset_per_current_factor_gradient",
                    doc = "The current factor's quotient is in V/(%/mm) as written.",
                ),
            ],
            doc = """
                Offset per unit of a linear gradient across the die, of threshold and of current
                factor, worst over its direction, NMOS and PMOS each with its own, with the output
                where it idles: what the input pair's, the sinks' and the mirror's common centroids
                cancel, which Monte Carlo mismatch doesn't model. Each limit is gradient_budget, a
                tenth of the offset budget for mismatch, over the gradient that the specs assume
                (blocks/process.py).
            """,
        ),
    },
)
