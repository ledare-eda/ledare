# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)
matching = corners("tt") * temperatures(-40, 27, 125) + corners("ff", "fs") * temperatures(-40)
middle = (r().lowest_output_per_supply + r().highest_output_per_supply) / 2 * condition().vdd
gradient_budget = 0.1 * r().max_ratio_3sigma

spec(
    dc_states = {
        "nominal_outputs": dc_state(
            testbench(bench().held, level = middle),
            typical = True,
            doc = """
                The reference current in and the outputs at the middle of their loads' range, as the
                ratios' and the matching's tests simulate the bank: where the symmetry test compares
                the drops in its wiring.
            """,
        ),
    },
    no_activity = "biased at DC: a bank of current mirrors, whose DC state carries their currents",
    tests = {
        "coupling": test(
            expect = [
                at_most(
                    sum(abs(layout().coupling["ibias"])),
                    r().max_ibias_coupling,
                    label = "ibias_coupling",
                ),
            ],
            doc = "Wiring from outputs that may step together into the common bias.",
        ),
        "ratios": test(
            conditions = pvt,
            measures = [point := bench().operating_point],
            expect = [
                within(
                    each(point.ratios),
                    each(point.weights),
                    relative = r().max_ratio_error,
                    label = "ratio_{}",
                    doc = "Each output's ratio, in A/A, about its weight.",
                ),
                at_most(
                    point.input_voltage,
                    condition().vdd - r().min_source_headroom,
                    label = "input_voltage",
                ),
                at_most(point.total_current, r().max_current, label = "current_budget"),
            ],
            doc = """
                Each output's current over the reference current, with the outputs at the middle of
                their loads' range; the input's voltage; and the current that the bank takes, the
                reference's and the outputs'.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The area of the layout that the layout generator draws.",
        ),
        "output_step": test(
            conditions = sweep("step_direction", q("-1 1"), q("1 1")),
            measures = [response := bench().output_step],
            expect = [
                at_most(response.bias_kick, r().max_step_kick, label = "step_ibias_kick"),
                at_most(
                    each(
                        {
                            "outa": response.outputs["outa"].absolute_error[0],
                            "outb": response.outputs["outb"].absolute_error[0],
                            "outc": response.outputs["outc"].absolute_error[0],
                        },
                    ),
                    r().max_step_error_20ns,
                    label = "step_error_20ns_{}",
                ),
                at_most(
                    each(
                        {
                            "outa": response.outputs["outa"].settling[0],
                            "outb": response.outputs["outb"].settling[0],
                            "outc": response.outputs["outc"].settling[0],
                        },
                    ),
                    r().max_step_settling_1pct,
                    label = "step_settling_1pct_{}",
                ),
                at_most(
                    each(
                        {
                            "outa": response.outputs["outa"].settling[1],
                            "outb": response.outputs["outb"].settling[1],
                            "outc": response.outputs["outc"].settling[1],
                        },
                    ),
                    r().max_step_settling_0p2pct,
                    label = "step_settling_0p2pct_{}",
                ),
            ],
            doc = """
                A 1 V step on outd in 1 ns, either way about the middle of the outputs' range, with
                the other outputs held there, at tt and 27 C. The kick on ibias, the other outputs'
                errors 20 ns later and their recovery within 1 % and 0.2 % have regression ceilings,
                not DAC budgets. See README.md, Output steps, for their baselines and headroom.
            """,
        ),
        "output_range": test(
            conditions = pvt,
            measures = [curve := bench().output_curve],
            expect = [
                at_most(
                    each(curve.outputs.low),
                    r().lowest_output_per_supply * condition().vdd,
                    label = "compliance_{}",
                ),
                at_least(
                    each(curve.outputs.high),
                    r().highest_output_per_supply * condition().vdd,
                    label = "highest_{}",
                ),
            ],
            doc = """
                The output voltages between which each output sinks within the band of its nominal
                current: the lowest is its compliance, and the highest says whether its output
                impedance is high enough. Each condition's sweep is to its own supply (README.md).
            """,
        ),
        "matching": test(
            conditions = matching,
            measures = [points := monte_carlo(bench().operating_point, samples = 100)],
            expect = [
                at_most(
                    each(3 * sigma(points.normalized_ratios)),
                    r().max_ratio_3sigma,
                    label = "ratio_3sigma_{}",
                    doc = "Each spread as a fraction of its output's weight.",
                ),
            ],
            doc = """
                The spread of each output's ratio from mismatch, over Monte Carlo samples at each
                condition, with the outputs at the middle of their range. It grows as the units'
                overdrive falls: at -40 C it is up to 5 % larger at the fast NMOS corners than at tt
                on sky130A (3 % on gf180mcuD), so the samples are at tt at three temperatures, and
                at ff and fs at -40 C. A standard deviation from 100 samples is known to about 7 %.
            """,
        ),
        "drift": test(
            conditions = corners("tt") * temperatures(-40, 27, 125),
            measures = [points := monte_carlo(bench().operating_point, samples = 100)],
            derived = [
                drift_outa := peak_to_peak(
                    points.normalized_ratios["outa"],
                    over = "temperature",
                    per = "corner",
                ),
                drift_outb := peak_to_peak(
                    points.normalized_ratios["outb"],
                    over = "temperature",
                    per = "corner",
                ),
                drift_outc := peak_to_peak(
                    points.normalized_ratios["outc"],
                    over = "temperature",
                    per = "corner",
                ),
                drift_outd := peak_to_peak(
                    points.normalized_ratios["outd"],
                    over = "temperature",
                    per = "corner",
                ),
            ],
            expect = [
                at_most(
                    each(
                        {
                            "outa": 3 * sigma(drift_outa),
                            "outb": 3 * sigma(drift_outb),
                            "outc": 3 * sigma(drift_outc),
                            "outd": 3 * sigma(drift_outd),
                        },
                    ),
                    r().max_ratio_drift_3sigma,
                    label = "ratio_drift_3sigma_{}",
                    doc = "Each output's spread of its parts' drifts, as a fraction of its weight.",
                ),
            ],
            doc = """
                Each output's ratio's drift over temperature, of each part: the most less the least
                of its ratio over the matching test's three temperatures at tt, of each Monte Carlo
                sample, the samples paired by their numbers, as sample k is one part at every
                condition; and the spread of those drifts over the parts. The calls are the matching
                test's at tt, which the pool simulates once.
            """,
        ),
        "gradient": test(
            measures = [cases := gradients(bench().operating_point)],
            expect = [
                at_most(
                    each(threshold_sensitivity(cases.normalized_ratios)),
                    to(gradient_budget / process().threshold_gradient, "m/V"),
                    label = "ratio_per_threshold_gradient_{}",
                    doc = """
                        The sensitivity is in 1/(V/m), of a ratio's error as a fraction of its
                        weight, held in m/V, as its budget is computed.
                    """,
                ),
                at_most(
                    each(current_factor_sensitivity(cases.normalized_ratios)),
                    gradient_budget / process().current_factor_gradient,
                    label = "ratio_per_current_factor_gradient_{}",
                ),
            ],
            doc = """
                Each output's error of its ratio, as a fraction of its weight, per unit of a linear
                gradient across the die, of threshold and of current factor, worst over its
                direction, with the outputs at the middle of their range: what the common-centroid
                array cancels, which Monte Carlo mismatch doesn't model. Each gradient may cause a
                tenth of the mismatch's budget, the share that every spec gives it; it adds to the
                random error at each place on the die, which the matching test still bounds by the
                whole budget. See README.md, "Gradients".
            """,
        ),
    },
)
