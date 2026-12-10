# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)
large = r().large_input_per_supply * condition().vdd
max_offset_3sigma = r().comparator_offset_3sigma * r().max_offset_3sigma_per_comparator_offset
gradient_budget = 0.1 * max_offset_3sigma

spec(
    dc_states = {
        "inputs_equal": dc_state(
            testbench(bench().inputs, held = q("0 V")),
            typical = True,
            doc = """
                The inputs equal, at half the supply, as the operating point's test simulates the
                preamplifier: where the symmetry test compares the drops in the wiring of its pair
                and loads.
            """,
        ),
        "steered_outn": dc_state(
            testbench(bench().inputs, held = large),
            steered = "inp",
            doc = """
                inp above inn by the large input, half the supply, as a SAR holds them while its
                residue is large, a decision period at least and the same sign through a run near
                full scale: the whole tail through outn's load, R1, the most current that it carries
                for longer than a decision.
            """,
        ),
        "steered_outp": dc_state(
            testbench(bench().inputs, held = -large),
            steered = "inn",
            doc = "inn above inp by the large input: the whole tail through outp's load, R2.",
        ),
    },
    no_activity = """
        biased at DC: an amplifier whose supply current is its bias, which its DC states carry,
        balanced and steered either way
    """,
    tests = {
        "frequency_response": test(
            conditions = pvt,
            measures = [response := bench().response],
            expect = [
                at_least(
                    response.gain,
                    r().min_gain,
                    label = "gain",
                    doc = "The gain, measured in V/V, held to the requirement in dB.",
                ),
                at_least(
                    response.bandwidth,
                    to(4.6 / (pi() * r().clock_period), "Hz"),
                    label = "bandwidth",
                    doc = """
                        The outputs settle to 1 % of a small step, 4.6 time constants, in half a
                        clock period, while the StrongARM resets.
                    """,
                ),
            ],
            doc = "Differential gain and bandwidth, driving the load.",
        ),
        "operating_point": test(
            conditions = pvt,
            measures = [op := bench().operating_point, offset := bench().offset],
            expect = [
                between(
                    (op.voltages["outp"] + op.voltages["outn"]) / 2,
                    r().min_output_common_mode_per_supply * condition().vdd,
                    r().max_output_common_mode_per_supply * condition().vdd,
                    label = "output_common_mode",
                ),
                within(
                    op.currents["VDD"],
                    p().bias_current * (1 + p().tail_ratio),
                    relative = 0.125,
                    label = "supply_current",
                    doc = """
                        The tail mirrors the bias current tail_ratio times, so the supply current is
                        the bias current times 1 + tail_ratio, within 12.5 %, unless the tail has
                        too little voltage across it to be a current source: rather than the
                        preamplifier's 10 %, as after layout on sky130A the tail's fingers, which
                        stand otherwise in their rows than the reference's, carry more than eight
                        times its current (README.md, "Supply current after layout").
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
                    absolute = r().max_systematic_offset,
                    label = "systematic_offset",
                    doc = "The target in the tolerance's unit, as within holds them in one.",
                ),
            ],
            doc = "The outputs' common mode, the supply current, and the offset without mismatch.",
        ),
        "recovery": test(
            conditions = pvt,
            measures = [recovery := bench().recovery],
            expect = [
                at_least(recovery.recovery, r().smallest_input, label = "output_after_large_input"),
                at_least(
                    each(recovery.least),
                    q("0 V"),
                    label = "{}_recovery_min",
                    doc = "Each bias node's least voltage over the recovery, by its name.",
                ),
                at_most(each(recovery.greatest), condition().vdd, label = "{}_recovery_max"),
            ],
            doc = """
                After a large input for a clock period, a small one of the other sign still reaches
                the StrongARM at its next decision.
            """,
        ),
        "offset": test(
            conditions = corners() * temperatures(-40, 27, 125),
            measures = [offsets := monte_carlo(bench().offset, samples = 50)],
            expect = [
                at_most(3 * sigma(offsets.offset), max_offset_3sigma, label = "offset_3sigma"),
                at_most(abs(mean(offsets.offset)), r().max_mean_offset, label = "offset_mean"),
            ],
            doc = """
                Input-referred offset from device mismatch, over Monte Carlo samples at each corner
                and temperature, held to a share of the comparator's, so that with the comparator's
                offset divided by the gain, the two together are well within the comparator's alone.
            """,
        ),
        "gradient": test(
            measures = [cases := gradients(bench().offset)],
            expect = [
                at_most(
                    threshold_sensitivity(cases.offset),
                    to(gradient_budget / process().threshold_gradient, "m"),
                    label = "offset_per_threshold_gradient",
                ),
                at_most(
                    current_factor_sensitivity(cases.offset),
                    gradient_budget / process().current_factor_gradient,
                    label = "offset_per_current_factor_gradient",
                ),
            ],
            doc = """
                Offset per unit of a linear gradient across the die, of threshold and of current
                factor, worst over its direction, NMOS and PMOS each with its own: what the input
                pair's quad cancels, which Monte Carlo mismatch doesn't model. Each gradient may
                cause a tenth of the budget for the offset from mismatch, as the low-offset OTA's
                spec gives it: a gradient's offset adds to the random offset at each place on the
                die, which the offset's test still bounds by the whole budget.
            """,
        ),
        "bias_headroom": test(
            conditions = pvt,
            measures = [headroom := bench().headroom],
            expect = [
                between(
                    each(headroom.voltages),
                    q("0 V"),
                    condition().vdd,
                    label = "{}_voltage",
                    doc = "Each bias node's voltage within the supply, by its name.",
                ),
            ],
            doc = """
                The bias nodes' headroom with the inputs equal: ibias, and the replica's tail and
                ref.
            """,
        ),
        "area": test(
            expect = [
                at_most(layout().width, r().max_width, label = "width"),
                at_most(layout().area, r().max_area, label = "area"),
            ],
            doc = "The width and area of the layout that the layout generator draws.",
        ),
    },
)
