# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the programs of the tests that read reports may not carry, which
the tests that hold them share (//ledare/signoff:reading_measuring_imports_test
and //framework_tests/private:reading_tests_imports_test): the checks' measuring,
which brings numpy, scipy, gdstk, ngspice and the routing's lowering, its
program, which links CP-SAT, into a program, those libraries, and the PDKs'
files and Ledare's copies of their models (decisions/signoff.md, "No
action's program contains a test's judging code")."""

load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)

MEASURING = [
    "ledare/layout/eda.py",
    "ledare/toolbox/signoff/electromigration/check.py",
    "ledare/signoff/symmetry/mirror.py",
    "ledare/spec/spec.py",
]

HEAVY = [
    "//ledare/layout/routing/lowering/program:lower",
    "//third_party/ngspice",
    "@pypi//gdstk",
    "@pypi//numpy",
    "@pypi//scipy",
]
