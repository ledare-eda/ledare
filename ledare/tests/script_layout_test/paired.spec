# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of the procedural layouts' actions, which simulates nothing",
    no_activity = "a fixture of the procedural layouts' actions, which simulates nothing",
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("2000e-12 m^2"), label = "area")],
            doc = """
                The cell that places the block drawn from its procedural layout twice, from its own
                script; the bounds are loose, as what is tested is that a script that places its
                children's cells is drawn at all. Its ports, in, out and vss, are held by its layout
                golden's pins and its LVS tests.
            """,
        ),
    },
)
