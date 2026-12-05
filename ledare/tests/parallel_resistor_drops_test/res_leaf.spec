# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "leaf resistor biased in its parent",
    no_activity = "leaf resistor biased at DC in its parent",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("5000e-12 m^2"), label = "area")],
            doc = "The single-resistor leaf cell's area.",
        ),
    },
)
