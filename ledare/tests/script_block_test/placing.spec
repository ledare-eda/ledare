# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of a script's build, whose spec checks it at one bias alone",
    no_activity = "a fixture of a script's build, whose spec checks it at one bias alone",
    tests = {
        "current": test(
            measures = [across := bench().across],
            expect = [between(across.currents["VIN"], q("1e-9 A"), q("1e-2 A"), label = "current")],
            doc = """
                The current through its chains across the supply, within loose bounds: the cheapest
                check that simulates the block, which places no device of its own. Its chains, the
                scripted block's module placed once a copy in series, are held by
                placing_circuit_test.
            """,
        ),
    },
)
