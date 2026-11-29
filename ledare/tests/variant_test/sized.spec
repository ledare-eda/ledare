# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of variants, which simulates nothing",
    no_activity = "a fixture of variants, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, r().min_area, r().max_area, label = "area")],
            doc = """
                The area of its cell, within its use's limits: what is tested is that a variant's
                requirements reach its spec.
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
                wiring: a use that asks for what only the schematic meets states 0 F, so that its
                check after layout alone falls short.
            """,
        ),
    },
)
