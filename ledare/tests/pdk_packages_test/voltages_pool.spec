# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "low": dc_state(bench().low_in, typical = True, doc = "Input held at ground."),
    },
    no_activity = "DC-only fixture exercising the voltage check on the electromigration pool",
    tests = {
        "supply": test(
            measures = [supply := bench().supply],
            expect = [at_most(supply.currents["VDD"], q("1 A"), label = "supply")],
            doc = "Trivial supply current check.",
        ),
    },
)
