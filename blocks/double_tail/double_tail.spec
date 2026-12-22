# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

period = r().clock_period
smallest = r().smallest_input
kickback = r().smallest_input * r().max_kickback_per_smallest_input
load_cv2 = to(r().load * condition().vdd ** 2, "J")
gradient_budget = 0.1 * r().max_offset_3sigma
swings = {
    "outp": condition().vdd * 0.05,
    "outn": condition().vdd * 0.05,
    "fn": q("0.0225 V"),
    "fp": q("0.0225 V"),
    "clk": condition().vdd,
    "clkb": condition().vdd,
}
decisions = (
    corners() * temperatures(-40, 125) * supplies(0.9, 1.0, 1.1)
    * sweep("common_mode", q("0.5 1"), q("0.8 1"))
)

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
                every cycle, at half the supply, its inputs on the DAC's top plates: the heaviest
                activity that its use sustains, a run of the same decision, as a conversion near a
                full scale makes, in which each decision charges the same output and discharges the
                same side of the input stage, which each reset restores. Its supply current is the
                larger at 0.8 of the supply on gf180mcuD, by a ninth, and at half of it on sky130A,
                by a fifth (README.md, "Electromigration"), so both ends of the input range are
                declared, and each sign, as the layout isn't symmetric. Two periods, the first from
                the initial operating point and the second periodic, which the electromigration test
                measures.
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
            doc = "As positive_at_half_supply, at 0.8 of the supply.",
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
                cycle, as a SAR's first decisions of a conversion near a full scale do: the DAC's
                bottom plates 0.4 of the supply apart at the top of the input range, 0.6 and 1.0 of
                it, which sends the first tail through one side from the clock's edge and steers the
                input stage, which the smallest input's runs hardly do (README.md,
                "Electromigration").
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
        "coupling": test(
            expect = [
                at_most(
                    sum(abs(layout().coupling["inp"]) * swings),
                    r().max_input_coupling,
                    label = "inp_coupling",
                ),
                at_most(
                    sum(abs(layout().coupling["inn"]) * swings),
                    r().max_input_coupling,
                    label = "inn_coupling",
                ),
            ],
            doc = """
                Aggressor wiring's charge into each input's differential signal, weighted by swing
                before the latch commits: each output moves half the 0.1 VDD differential swing, the
                integrating nodes half of 45 mV, and clocks the supply. Each input's charge adds its
                aggressors', each by its own swing, in their names' order. The weights keep the
                coupling's regression comparison (README.md, "Coupling regression").
            """,
        ),
        "decisions": test(
            conditions = decisions,
            measures = [cycles := bench().decisions],
            derived = [kick := greatest(cycles.cycles.kickback)],
            expect = [
                is_true(worst(cycles.cycles.decided), label = "correct_decisions"),
                at_most(
                    worst(cycles.cycles.decision_time),
                    r().max_decision_time,
                    label = "decision_time",
                ),
                at_most(worst(cycles.cycles.kickback), kickback, label = "kickback"),
                at_most(
                    peak_to_peak(
                        kick,
                        over = "common_mode",
                        per = ["corner", "temperature", "supply"],
                    ),
                    r().max_kickback_variation_per_smallest_input * r().smallest_input,
                    label = "kickback_variation",
                    doc = """
                        The part of the kickback that depends on the input's common mode: at each
                        corner, temperature and supply, the greatest kickback of a run at one common
                        mode less that at the other.
                    """,
                ),
                at_most(
                    worst(abs(cycles.residuals)),
                    kickback,
                    label = "residual",
                    doc = """
                        What a decision leaves on the DAC's top plates for the next, where the next
                        cycle's input is its own: each such cycle's, by its position.
                    """,
                ),
                at_most(
                    worst(cycles.cycles[1:].reset_high),
                    0.05 * condition().vdd,
                    label = "reset_level",
                    doc = """
                        The outputs reset to ground between decisions, the higher of them read; the
                        first cycle starts from the initial operating point.
                    """,
                ),
                at_least(
                    worst(cycles.cycles[1:].precharge_level),
                    (1 - 0.05) * condition().vdd,
                    label = "precharge_level",
                    doc = """
                        The input stage's integrating nodes, fn and fp, reset to the supply, the
                        lower read.
                    """,
                ),
                at_least(
                    worst(cycles.cycles[1:].energy),
                    load_cv2,
                    label = "energy",
                    doc = """
                        Each decision pulls an output up from ground, where the reset left it, its
                        load's C V from the supply, and the comparator's own nodes besides: so a
                        decision takes more than the load's C V^2, a floor that checks the
                        measurement's sign.
                    """,
                ),
                at_most(worst(cycles.cycles[1:].energy), r().max_energy, label = "energy_budget"),
            ],
            doc = """
                Small inputs of either sign are resolved within the time limit, moving the inputs
                little and by much the same at either common mode, and the outputs and the input
                stage reset in between. Each sign follows each sign once, and the residual is
                measured where an input repeats. And the energy that a decision takes.
            """,
        ),
        "area": test(
            expect = [
                at_most(layout().width, r().max_width, label = "width"),
                at_most(layout().area, r().max_area, label = "area"),
            ],
            doc = "The width and area of the layout that the layout generator draws.",
        ),
        "late_clkb": test(
            conditions = decisions,
            measures = [cycles := bench().late_clkb],
            expect = [is_true(worst(cycles.cycles.decided), label = "correct_decisions_late_clkb")],
            doc = """
                With clkb as late as the clock generator may make it, inputs of either sign in turn
                are still decided correctly. (The decisions take longer, where the margin is
                smallest by more than clkb is late; the time limit is for the clocks' nominal
                timing.)
            """,
        ),
        "systematic_offset": test(
            conditions = sweep("common_mode", q("0.5 1"), q("0.8 1")),
            measures = [offset := bench().systematic_offset],
            expect = [
                within(
                    offset.offset,
                    q("0 V"),
                    absolute = r().max_systematic_offset,
                    label = "systematic_offset",
                ),
            ],
            doc = """
                Without mismatch, the offset that the layout's asymmetry gives (the schematic is
                symmetric).
            """,
        ),
        "offset": test(
            measures = [offsets := monte_carlo(bench().offset, samples = 176)],
            expect = [
                at_most(3 * sigma(offsets.offset), r().max_offset_3sigma, label = "offset_3sigma"),
                at_most(abs(mean(offsets.offset)), r().max_mean_offset, label = "offset_mean"),
            ],
            doc = """
                Input-referred offset from device mismatch, over Monte Carlo samples at the nominal
                condition and a common mode of 0.6 of the supply, in the inputs' difference at clk's
                rising edge: the inputs' own capacitance takes a share of each of the DAC's steps.
                176 samples, as of 30 the 95 % bound that the spec holds to the limit, 1.28 times
                the estimate, failed sky130A's, whose 3-sigma offset is 85 % of its limit; of 176,
                1.10 times, it passes with a 90 % chance at that spread (README.md).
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
                factor, worst over its direction, NMOS and PMOS each with its own, at the common
                mode of the offset's test: what a cross-coupled quad of the input pair cancels,
                which Monte Carlo mismatch doesn't model. Each limit is gradient_budget, a tenth of
                the offset budget for mismatch, over the gradient that the specs assume.
            """,
        ),
    },
)
