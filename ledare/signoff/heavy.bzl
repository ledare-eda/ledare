# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the programs of the tests that read reports may not carry, which
the tests that hold them share (//ledare/signoff:reading_measuring_imports_test
and //framework_tests/private:reading_tests_imports_test): the checks' measuring,
which brings numpy, scipy, gdstk, ngspice and the routing's lowering, its
program, which links CP-SAT, into a program, those libraries, and the PDKs'
files and Ledare's copies of their models (decisions/verification.md, "No
action's program contains a test's judging code")."""

load("//ledare:users.bzl", "USERS")

visibility(USERS)

MEASURING = [
    "ledare/layout/eda.py",
    "ledare/signoff/electromigration/check.py",
    "ledare/signoff/symmetry/mirror.py",
    "ledare/sim/simulator.py",
    "ledare/spec/spec.py",
]

HEAVY = [
    "//ledare/layout/routing/lowering/program:lower",
    "//ledare/pdk:gf180mcuD_mismatch_models",
    "//ledare/pdk:gf180mcuD_models",
    "//ledare/pdk:sky130A_mismatch_models",
    "//ledare/pdk:sky130A_models",
    "//third_party/ngspice",
    "@gf180mcu//:gf180mcuD",
    "@pypi//gdstk",
    "@pypi//numpy",
    "@pypi//scipy",
    "@sky130//:sky130A",
]
