# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of sweeps, which simulates nothing",
    no_activity = "a fixture of sweeps, which simulates nothing",
    tests = {
        "width": test(
            expect = [at_most(p().w, q("10 um"), label = "width")],
            doc = "The parent's own width, which a sweep's variants change.",
        ),
    },
)
