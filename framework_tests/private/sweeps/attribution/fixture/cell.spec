# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "minimal attribution fixture",
    no_activity = "minimal attribution fixture",
    tests = {
        "current": test(
            measures = [idle := bench().idle],
            expect = [
                within(
                    idle.currents["VA"],
                    q("0 A"),
                    absolute = q("1e-6 A"),
                    label = "input_current",
                ),
            ],
            doc = "Trivial zero-current check.",
        ),
    },
)
