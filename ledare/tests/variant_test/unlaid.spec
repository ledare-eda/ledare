# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of variants, whose ports connect to nothing",
    no_activity = "a fixture of variants, whose ports connect to nothing",
    tests = {
        "current": test(
            measures = [idle := bench().idle],
            expect = [
                within(
                    idle.currents["VA"],
                    q("0 A"),
                    absolute = q("1e-9 A"),
                    label = "input_current",
                ),
            ],
            doc = """
                The current into its input, which nothing in the block connects: the cheapest check
                that simulates it. Its circuit, one module of its two ports and no device, is held
                by built_files_test.
            """,
        ),
    },
)
