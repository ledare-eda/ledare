"""What the programs of the tests that read reports may not carry, which
the tests that hold them share (//ic/ledare/signoff:reading_measuring_imports_test
and //ic/framework_tests:reading_tests_imports_test): the checks' measuring,
which brings numpy, scipy, gdstk and ngspice into a program, those
libraries, and the PDKs' files and Ledare's copies of their models
(decisions/verification.md, "No action's program contains a test's judging
code")."""

load("//ic/ledare:users.bzl", "USERS")

visibility(USERS)

MEASURING = [
    "ic/ledare/layout/eda.py",
    "ic/ledare/signoff/electromigration/check.py",
    "ic/ledare/layout/extraction.py",
    "ic/ledare/signoff/symmetry/mirror.py",
    "ic/ledare/sim/simulator.py",
    "ic/ledare/spec/spec.py",
]

HEAVY = [
    "//ic/ledare/pdk:gf180mcuD_mismatch_models",
    "//ic/ledare/pdk:gf180mcuD_models",
    "//ic/ledare/pdk:sky130A_mismatch_models",
    "//ic/ledare/pdk:sky130A_models",
    "//tools/ngspice",
    "@gf180mcu//:gf180mcuD",
    "@pypi//gdstk",
    "@pypi//highspy",
    "@pypi//numpy",
    "@pypi//scipy",
    "@sky130//:sky130A",
]
