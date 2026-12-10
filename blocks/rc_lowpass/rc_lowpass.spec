# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

pvt = corners() * temperatures(-40, 27, 125)
plates = to(pdk().capacitor_classes["mim"].density * p().c_width * p().c_length, "F")

spec(
    no_dc_state = "a resistor into an unloaded capacitor: no DC current",
    no_activity = "its current is its driver's signal",
    tests = {
        "cutoff": test(
            conditions = pvt,
            measures = [response := bench().response, capacitance := bench().input_capacitance],
            expect = [
                within(
                    response.bandwidth,
                    p().target_cutoff,
                    relative = r().max_cutoff_error,
                    label = "cutoff",
                    doc = """
                        The cutoff within its relative error of the target that the dimensions were
                        chosen for. Corners vary only the transistors, so the spread is that of
                        temperature.
                    """,
                ),
                within(
                    amplitude_db(response.gain),
                    q("0 dB"),
                    factor = q("0.05 dB"),
                    label = "passband_gain",
                    doc = """
                        A check of the circuit, not a requirement: unloaded, a first-order low-pass
                        passes a hundredth of its cutoff at 0 dB (less 0.0004 dB), so a gain further
                        from it says that something else divides the signal. Measured in V/V, held
                        in dB as a ratio of amplitudes.
                    """,
                ),
                at_least(
                    capacitance.capacitance,
                    plates,
                    label = "capacitance",
                    doc = """
                        The capacitor's plates alone, at the PDK's density, without their edges or
                        the wiring: a floor that checks the measurement (its sign, its frequency).
                    """,
                ),
                at_most(
                    capacitance.capacitance,
                    r().max_capacitance,
                    label = "capacitance_budget",
                    doc = "What the filter costs what drives it.",
                ),
            ],
            doc = """
                The cutoff and the passband's gain over corners and temperatures, and the
                capacitance that the input presents.
            """,
        ),
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The area of the layout that the layout generator draws.",
        ),
    },
)
