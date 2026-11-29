# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

spec(
    no_dc_state = "a fixture of sweeps, which a test simulates",
    no_activity = "a fixture of sweeps, which a test simulates",
    tests = {
        "gate": test(
            measures = [biased := bench().gate],
            expect = [within(biased.voltages["a"], q("0.1 V"), q("3 V"), label = "gate")],
            doc = "The diode's gate at the bias, within loose bounds.",
        ),
    },
)
