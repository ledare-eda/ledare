# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    dc_states = {
        "biased": dc_state(
            bench().biased,
            typical = True,
            doc = "Nominal DC bias driving unequal currents through the two parallel resistors.",
        ),
    },
    no_activity = "DC bias fixture: no switching activity",
    tests = {
        "supply_current": test(
            measures = [op := bench().op],
            expect = [
                between(op.currents["VDD"], q("5 uA"), q("500 uA"), label = "supply_current"),
            ],
            doc = "The pair conducts cleanly above the symmetry drop threshold and within limits.",
        ),
    },
)
