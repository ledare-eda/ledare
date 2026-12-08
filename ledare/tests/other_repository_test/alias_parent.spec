# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a cross-repository signoff_tree fixture, which simulates nothing",
    no_activity = "a cross-repository signoff_tree fixture, which simulates nothing",
    tests = {
        "trivial": test(
            expect = [at_least(q("1 V"), q("0 V"), label = "trivial")],
        ),
    },
)
