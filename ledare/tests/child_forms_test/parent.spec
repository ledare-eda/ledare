# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture for child_forms analysis tests",
    no_activity = "a fixture for child_forms analysis tests",
    tests = {
        "ok": test(
            expect = [at_least(q("1 V"), r().min_v, label = "ok")],
        ),
    },
)
