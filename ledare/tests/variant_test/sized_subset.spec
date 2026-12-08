# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of variants, which simulates nothing",
    no_activity = "a fixture of variants, which simulates nothing",
    tests = {
        "gate_coupling": test(
            conditions = corners("tt", "ss"),
            after_layout = after_layout(
                conditions = corners("tt"),
                pdks = ["sky130A"],
                why = "narrowed on sky130A alone",
            ),
            expect = [
                at_most(
                    sum(abs(layout().coupling["g"])),
                    r().max_gate_coupling,
                    label = "unextracted",
                ),
            ],
        ),
    },
)
