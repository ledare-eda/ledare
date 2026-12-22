# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

period = r().clock_period
smallest = r().smallest_input
load_cv2 = to(r().load * condition().vdd ** 2, "J")
gradient_budget = 0.1 * r().max_offset_3sigma
decisions = corners() * temperatures(-40, 125) * sweep("common_mode", q("0.5 1"), q("0.8 1"))
systematic = corners() * temperatures(-40, 27, 125) * sweep("common_mode", q("0.5 1"), q("0.8 1"))

spec(
    no_dc_state = """
        a clocked comparator: no DC state carries its current, which comes from its activity
    """,
    activities = {
        "positive_at_half_supply": activity(
            testbench(
                bench().clocked,
                difference = smallest,
                common_mode = 0.5 * condition().vdd,
                clkb_delay = q("0 s"),
            ),
            stop = period * 2,
            step = period / 400,
            max_step = period / 400,
            period = period,
            doc = """
                Clocked without pause at its use's clock, deciding the smallest input, positive,
                every cycle, at half the supply: the heaviest activity that its use sustains, a run
                of the same decision, as a conversion near a full scale makes, in which each
                decision discharges the same side's nodes and output, which each reset charges again
                from the supply. Two periods, the first from the initial operating point, which
                resets nothing, and the second periodic, which the electromigration test measures.
                Each end of the input range is declared, and each sign, as the layout isn't
                symmetric (README.md, "Electromigration").
            """,
        ),
        "negative_at_half_supply": activity(
            testbench(
                bench().clocked,
                difference = -smallest,
                common_mode = 0.5 * condition().vdd,
                clkb_delay = q("0 s"),
            ),
            stop = period * 2,
            step = period / 400,
            max_step = period / 400,
            period = period,
            doc = "As positive_at_half_supply, the smallest input negative.",
        ),
        "positive_at_0_8_of_supply": activity(
            testbench(
                bench().clocked,
                difference = smallest,
                common_mode = 0.8 * condition().vdd,
                clkb_delay = q("0 s"),
            ),
            stop = period * 2,
            step = period / 400,
            max_step = period / 400,
            period = period,
            doc = """
                As positive_at_half_supply, at 0.8 of the supply, where its supply current is the
                larger.
            """,
        ),
        "negative_at_0_8_of_supply": activity(
            testbench(
                bench().clocked,
                difference = -smallest,
                common_mode = 0.8 * condition().vdd,
                clkb_delay = q("0 s"),
            ),
            stop = period * 2,
            step = period / 400,
            max_step = period / 400,
            period = period,
            doc = "As positive_at_0_8_of_supply, the smallest input negative.",
        ),
        "large_positive_at_0_8_of_supply": activity(
            testbench(
                bench().clocked,
                difference = 0.4 * condition().vdd,
                common_mode = 0.8 * condition().vdd,
                clkb_delay = q("0 s"),
            ),
            stop = period * 2,
            step = period / 400,
            max_step = period / 400,
            period = period,
            steered = port("inp"),
            doc = """
                Clocked without pause at its use's clock, deciding a large input, positive, every
                cycle, as a SAR's first decisions of a conversion near a full scale do: the inputs
                0.4 of the supply apart at the top of the input range, 0.6 and 1.0 of it, which
                sends the tail through one side from the clock's edge and steers the input pair,
                which the smallest input's runs hardly do (README.md, "Electromigration").
            """,
        ),
        "large_negative_at_0_8_of_supply": activity(
            testbench(
                bench().clocked,
                difference = -0.4 * condition().vdd,
                common_mode = 0.8 * condition().vdd,
                clkb_delay = q("0 s"),
            ),
            stop = period * 2,
            step = period / 400,
            max_step = period / 400,
            period = period,
            steered = port("inn"),
            doc = "As large_positive_at_0_8_of_supply, the large input negative.",
        ),
    },
    tests = {
        "decisions": test(
            conditions = decisions,
            measures = [cycles := bench().decisions],
            expect = [
                is_true(worst(cycles.cycles.decided), label = "correct_decisions"),
                at_most(
                    worst(cycles.cycles.decision_time),
                    r().max_decision_time,
                    label = "decision_time",
                ),
                at_least(
                    worst(cycles.cycles[1:].reset_low),
                    0.95 * condition().vdd,
                    label = "reset_level",
                    doc = """
                        The outputs reset to the supply between decisions, the lower of them read;
                        the first cycle starts from the initial operating point.
                    """,
                ),
                at_least(
                    worst(cycles.cycles[1:].energy),
                    load_cv2,
                    label = "energy",
                    doc = """
                        Each decision pulls an output down from the supply, where the reset left it,
                        and the reset charges its load back: so a decision takes more than the
                        load's C V^2, a floor that checks the measurement's sign.
                    """,
                ),
                at_most(worst(cycles.cycles[1:].energy), r().max_energy, label = "energy_budget"),
            ],
            doc = """
                Small inputs of either sign, in turn, are resolved within the time limit, the
                outputs reset to the supply in between; and the energy that a decision takes.
            """,
        ),
        "late_clkb": test(
            conditions = decisions,
            measures = [cycles := bench().late_clkb],
            expect = [is_true(worst(cycles.cycles.decided), label = "correct_decisions_late_clkb")],
            doc = """
                With clkb as late as the clock generator may make it, against the clock's edges,
                small inputs of either sign in turn are still decided correctly. (The time limit is
                for the clocks' nominal timing.)
            """,
        ),
        "area": test(
            expect = [
                at_most(layout().width, r().max_width, label = "width"),
                at_most(layout().area, r().max_area, label = "area"),
            ],
            doc = "The width and area of the layout that the layout generator draws.",
        ),
        "systematic_offset": test(
            conditions = systematic,
            measures = [bracket := bench().threshold],
            expect = [
                at_least(bracket.lower, -r().max_systematic_offset, label = "threshold_lower"),
                at_most(bracket.upper, r().max_systematic_offset, label = "threshold_upper"),
                at_most(bracket.half_width, q("150e-6 V"), label = "threshold_half_width"),
            ],
            doc = """
                The decision threshold without mismatch or gradient, over process, temperature and
                common mode. The full resolved bracket must lie within the regression guard;
                unresolved cycles widen it and may fail the precision guard.
            """,
        ),
        "offset": test(
            measures = [offsets := monte_carlo(bench().offset, samples = 30)],
            expect = [
                at_most(3 * sigma(offsets.offset), r().max_offset_3sigma, label = "offset_3sigma"),
                at_most(abs(mean(offsets.offset)), r().max_mean_offset, label = "offset_mean"),
            ],
            doc = """
                Input-referred offset from device mismatch, over Monte Carlo samples at the nominal
                condition and a common mode of half the supply, where the comparator decides on a
                capacitor DAC's top plates. The offset grows with the common mode, beyond the limit
                at 0.8 of the supply; a preamplifier, which alone drives the inputs that high,
                divides it by its gain (see README.md).
            """,
        ),
        "gradient": test(
            measures = [cases := gradients(bench().regeneration)],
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
                factor, worst over its direction, NMOS and PMOS each with its own, at a common mode
                of half the supply: what a cross-coupled quad of the input pair cancels, which Monte
                Carlo mismatch doesn't model. Each limit is gradient_budget, a tenth of the offset
                budget for mismatch, over the gradient that the specs assume.
            """,
        ),
    },
)
