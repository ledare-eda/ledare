# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = """
        a fixture of a placed matched group's keep-off, whose child is measured on its own
    """,
    no_activity = """
        a fixture of a placed matched group's keep-off, whose child is measured on its own
    """,
    tests = {
        "area": test(
            expect = [between(layout().area, q("1e-12 m^2"), q("2000e-12 m^2"), label = "area")],
            doc = """
                The cell that routes over a placed matched group; the bounds are loose, as what is
                tested is that it is drawn and where.
            """,
        ),
    },
)
