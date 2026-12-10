# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)
middle = (r().lowest_output_per_supply + r().highest_output_per_supply) / 2 * condition().vdd
highest_input = condition().vdd - r().min_source_headroom
gradient_budget = 0.1 * r().max_matching_3sigma

spec(
    dc_states = {
        "midcode": dc_state(
            testbench(
                bench().clamped,
                a = q("0 V"),
                b = q("0 V"),
                c = condition().vdd,
                outp_level = middle,
                outn_level = middle,
            ),
            typical = True,
            doc = """
                Code 4, both outputs held at the middle of the receiver's range: the loading of the
                matching's and the gradients' measurements, and of the extracted wiring's drops.
            """,
        ),
        "full_scale_outp": dc_state(
            testbench(
                bench().clamped,
                a = condition().vdd,
                b = condition().vdd,
                c = condition().vdd,
                outp_level = middle,
                outn_level = middle,
            ),
            doc = """
                Code 7, both outputs at the middle of the receiver's range: every unit's current
                through outp, but the dummy LSB's, which always flows through outn; outp's largest
                current.
            """,
        ),
        "full_scale_outn": dc_state(
            testbench(
                bench().clamped,
                a = q("0 V"),
                b = q("0 V"),
                c = q("0 V"),
                outp_level = middle,
                outn_level = middle,
            ),
            doc = """
                Code 0, both outputs at the middle of the receiver's range: every unit's current
                through outn, its largest.
            """,
        ),
    },
    no_activity = """
        steered DC: nothing in it switches between code updates, and its DC states carry each code's
        currents
    """,
    tests = {
        "transfer": test(
            conditions = pvt
            * sweep("output_case", q("0 1"), q("1 1"), q("2 1"), q("3 1"), q("4 1")),
            measures = [curve := bench().transfer],
            expect = [
                within(
                    each(curve.linearity),
                    q("0 LSB"),
                    absolute = r().max_systematic_error,
                    label = "{}",
                ),
                within(
                    curve.gain_error,
                    q("0 1"),
                    absolute = r().max_gain_error,
                    label = "gain_error",
                ),
                within(curve.offset, q("0 LSB"), absolute = r().max_offset, label = "offset"),
                at_most(worst(curve.current_budget), r().max_current, label = "current_budget"),
                within(
                    each(curve.current_budget),
                    9 * p().reference_current,
                    relative = 0.1,
                    label = "current_code{}",
                    doc = """
                        Each code's current is within a tenth of nine reference currents, the
                        parameters' design current: a check that the array draws what its reference
                        sets; the requirements' fixed ceiling bounds what it costs.
                    """,
                ),
                at_most(each(curve.input_voltage), highest_input, label = "input_voltage_code{}"),
            ],
            doc = """
                PVT linearity, absolute gain and offset, and every code's current, with the outputs
                clamped at the lowest, the middle or the highest of the receiver's range, both alike
                or one low and one high: each boundary and the centre get the entire code transfer.
                The fixed current ceiling prevents a variant improving matching simply by raising
                its reference without paying for that current.
            """,
        ),
        "transfer_into_receiver": test(
            conditions = pvt * sweep("output_case", q("5 1")),
            measures = [curve := bench().receiver_transfer],
            expect = [
                within(
                    each(curve.linearity),
                    q("0 LSB"),
                    absolute = r().max_systematic_error,
                    label = "{}",
                ),
                within(
                    curve.gain_error,
                    q("0 1"),
                    absolute = r().max_gain_error,
                    label = "gain_error",
                ),
                within(curve.offset, q("0 LSB"), absolute = r().max_offset, label = "offset"),
                at_most(worst(curve.current_budget), r().max_current, label = "current_budget"),
                within(
                    each(curve.current_budget),
                    9 * p().reference_current,
                    relative = 0.1,
                    label = "current_code{}",
                ),
                at_most(each(curve.input_voltage), highest_input, label = "input_voltage_code{}"),
            ],
            doc = """
                The transfer's checks with both outputs at the middle of the receiver's range
                through its resistance, the sixth output case: the dynamic receiver's code-dependent
                DC drops must not be fitted away by comparing each transient only to its own loaded
                DC point.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "A fixed area ceiling makes a sweep pay for larger matching units.",
        ),
        "matching": test(
            measures = [curves := monte_carlo(bench().middle_transfer, samples = 100)],
            expect = [
                at_most(
                    each(3 * sigma(curves.linearity)),
                    r().max_matching_3sigma,
                    label = "{}_3sigma",
                ),
            ],
            doc = """
                Worst per-code 3-sigma spread at nominal PVT, from 100 samples: a standard deviation
                of each signed DNL or INL entry, never an absolute maximum, not a yield claim on the
                maximum error across an entire transfer. The systematic error is the transfer's
                test's.
            """,
        ),
        "gradient": test(
            measures = [cases := gradients(bench().middle_transfer)],
            expect = [
                at_most(
                    each(threshold_sensitivity(cases.linearity)),
                    to(gradient_budget / process().threshold_gradient, "LSB*m/V"),
                    label = "{}_per_threshold_gradient",
                    doc = """
                        The sensitivity is in LSB/(V/m), held in LSB*m/V, as its budget is computed.
                    """,
                ),
                at_most(
                    each(current_factor_sensitivity(cases.linearity)),
                    gradient_budget / process().current_factor_gradient,
                    label = "{}_per_current_factor_gradient",
                ),
            ],
            doc = """
                Each gradient's worst direction consumes at most a tenth of the mismatch budget:
                central finite differences on each signed code error before reducing the directions,
                as a maximum absolute DNL or INL before differentiation would hide an odd response
                at a centroid. The gradients that the specs assume (blocks/process.py) are no PDK's
                guarantees.
            """,
        ),
        "code_transition": test(
            conditions = pvt
            * points(
                "transition",
                columns = ["before", "after"],
                rows = [
                    [q("0 1"), q("7 1")],
                    [q("7 1"), q("0 1")],
                    [q("3 1"), q("4 1")],
                    [q("4 1"), q("3 1")],
                ],
            ),
            measures = [response := bench().transition],
            expect = [
                at_most(response.absolute_error[0], r().max_sampled_error, label = "sampled_error"),
                at_most(response.settling, r().max_settling_time, label = "settling"),
                at_least(response.drive_energy, q("0 J"), label = "drive_energy"),
                at_most(response.drive_energy, r().max_drive_energy, label = "drive_energy_budget"),
            ],
            doc = """
                Full-scale and major-carry updates, 0 to 7, 7 to 0, 3 to 4 and 4 to 3, into the
                receiver's resistance, at the middle of its range. Both digital polarities ramp in 1
                ns with zero relative skew; a skew can be characterized with the type's skew; this
                spec assumes the parent supplies the stated complementary edges.
            """,
        ),
    },
)
