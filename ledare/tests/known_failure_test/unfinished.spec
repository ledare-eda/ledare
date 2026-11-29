# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a test block, which no bench biases",
    no_activity = "a test block, which no bench drives",
    tests = {
        "area": test(
            expect = [at_most(layout().area, q("1e-6 m^2"), label = "area")],
            doc = """
                The area of its cell, which it meets on every process: an expectation that the
                reports test lists as known, to find it named as one that meets its limit. Its
                ports, b, g and d, are held by its layout golden's pins and its LVS test.
            """,
        ),
        "schematic_only": test(
            expect = [
                at_most(
                    sum(abs(layout().coupling["g"])),
                    r().max_gate_coupling,
                    label = "unextracted",
                ),
            ],
            doc = """
                The coupling into the gate from its wiring, 0 before layout, as the schematic has no
                wiring: where its use asks for what only the schematic meets, 0 F, its check after
                layout alone falls short, which its target lists for `postlayout`.
            """,
        ),
    },
)
