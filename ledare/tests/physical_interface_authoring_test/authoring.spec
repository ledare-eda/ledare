# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "physical interface authoring fixture with no DC simulation",
    no_activity = "physical interface authoring fixture with no activity simulation",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("50000e-12 m^2"), label = "area")],
            doc = "Checks that the checked layout draws within a loose bounding area.",
        ),
    },
)
