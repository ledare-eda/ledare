# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of requirement files, whose ports connect to nothing",
    no_activity = "a fixture of requirement files, whose ports connect to nothing",
    tests = {
        "level": test(
            measures = [driven := bench().level],
            expect = [
                within(driven.voltages["a"], r().level, absolute = q("1e-9 V"), label = "level"),
                at_most(driven.voltages["a"], r().max_level, label = "max_level"),
            ],
            doc = """
                The level that the bench drives, which its declaration takes from the requirements,
                within 1 nV of the requirement, and at most its limit, which the test takes from
                them too: without the requirement file in either, reading the requirements fails,
                and so does the test.
            """,
        ),
    },
)
