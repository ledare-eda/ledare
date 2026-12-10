# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "fixture with no connected devices",
    no_activity = "fixture with no connected devices",
    tests = {
        "current": test(
            measures = [idle := bench().idle],
            expect = [
                within(
                    idle.currents["VA"],
                    q("0 A"),
                    absolute = q("1e-9 A"),
                    label = "input_current",
                ),
            ],
            doc = "Trivial zero-current check.",
        ),
    },
)
