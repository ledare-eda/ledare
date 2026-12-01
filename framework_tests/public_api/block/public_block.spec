# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a public-API visibility fixture that simulates nothing",
    no_activity = "a public-API visibility fixture that simulates nothing",
    tests = {
        "area": test(
            expect = [at_most(layout().area, r().max_area, label = "area")],
            doc = "The drawn cell area stays within the fixture requirement.",
        ),
    },
)
