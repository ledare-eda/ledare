# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of a drawn schematic's build, whose spec checks it at one bias alone",
    no_activity = "a fixture of a drawn schematic's build, whose spec checks it at one bias alone",
    tests = {
        "current": test(
            measures = [supply := bench().supply],
            expect = [
                between(supply.currents["VDD"], q("1e-9 A"), q("1e-2 A"), label = "supply_current"),
            ],
            doc = """
                The current that the stages draw from the supply, within loose bounds: the cheapest
                check that simulates the block, which places no device of its own. Its two stages,
                the stage's module placed twice in series, are held by circuits_test.
            """,
        ),
    },
)
