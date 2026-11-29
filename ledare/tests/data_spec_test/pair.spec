# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the tests', whose activity alone they read",
    activities = {
        "driven": activity(
            bench().driven,
            stop = q("20 ns"),
            step = q("10 ps"),
            period = q("10 ns"),
            doc = "An activity whose input copies of the pair's first stage drive.",
        ),
    },
    tests = {
        "supply": test(
            measures = [supply := bench().supply],
            expect = [at_most(supply.currents["VDD"], q("1 A"), label = "supply")],
        ),
    },
)
