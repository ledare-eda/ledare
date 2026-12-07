# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The conformance suite of a PDK's answers, which the PDK's package calls for
the checks that its list names (decisions/pdks_and_tools.md, "A deck's answer
is checked on every PDK by a fixture that breaks the hazard, ...";
proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.18)."""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")

visibility(INTERNAL)

# The hazards whose fixtures the sign-off program checks: the suite's but the
# antenna's, which a deck answers on every PDK.
CONFORMANCE_HAZARDS = [
    "contact_coverage",
    "device_sizes",
    "matched_cuts",
    "mos_capacitor_area",
    "redundant_cuts",
    "routing_over_resistors",
    "speed_critical_fanout",
    "tap_contacts",
    "tap_distance",
    "well_bias",
]

# The fixtures that the program reports: the hazards', the antenna's among
# them, whose report the suite reads so that the program's failure on it
# fails the suite, though a deck answers its hazard; and the variants.
CONFORMANCE_CASES = CONFORMANCE_HAZARDS + [
    "antenna",
    "matched_cuts_unmatched",
    "redundant_cuts_stated",
    "redundant_cuts_two",
    "repaired_in_cell",
    "repaired_in_child",
]

# The fixtures of the checks that read the electromigration check's pool
# that their own programs report.
CONFORMANCE_POOLED = [
    "preferred_resistors",
    "resistors",
]

def _fixture(name):
    return Label("//ledare/signoff:fixtures/" + name)

def hazard_conformance_test(name, pdk, list, files, estimates = [], **kwargs):
    """The conformance suite of the PDK `pdk`, for the checks that `list` names.

    Each fixture that breaks a hazard is checked as the PDK answers it: by a
    deck, which must check and report the rules that it names, by Ledare's
    check, which must find it, or as unchecked, which the report must say
    (//ledare/signoff:conformance_test.py). The suite holds the fixtures of
    the checks that the PDK's list has an entry of, whichever its kind, and
    skips the others. The fixtures' reports are those that the build writes
    (//ledare/signoff:conformance_fixture_files), of the PDKs that Ledare
    bundles.

    Args:
      name: The test's name.
      pdk: The PDK's name, as its descriptor gives it.
      list: The PDK's compiled list (`ledare_pdk`'s output group `list`).
      files: The PDK's test libraries that carry the files of its that the
        suite reads: its checks' configurations and its tools' files.
      estimates: The PDK package's libraries of its estimates of the checks'
        figures, which the checks hold, and so the fixtures.
      **kwargs: Passed to the `py_test`.
    """
    py_test(
        name = name,
        # Medium, as it runs DRC: 7.9 s on gf180mcuD and 4.9 s on sky130A at
        # 7 jobs (2026-11-26), and 38.9 s and 21.2 s in a run of 4,224 tests
        # at 16 jobs (2026-11-22), when the suite measured the fixtures
        # itself.
        size = "medium",
        srcs = [Label("//ledare/signoff:conformance_test.py")],
        args = [pdk, "--list=$(rlocationpath %s)" % list],
        data = [list, _fixture("%s.answers.binpb" % pdk)] + [
            _fixture("%s_%s.report.binpb" % (case, pdk))
            for case in CONFORMANCE_CASES
        ] + [
            _fixture("%s_%s.resistor_currents_report.binpb" % (case, pdk))
            for case in CONFORMANCE_POOLED
        ] + [
            _fixture("preferred_resistors_%s.preferred_resistor_currents_report.binpb" % pdk),
            _fixture("high_voltage_well_%s.high_voltage_wells_report.binpb" % pdk),
            _fixture("voltage_%s.voltages_report.binpb" % pdk),
            _fixture("poly_%s.poly_currents_report.binpb" % pdk),
            _fixture("poly_%s.narrow_poly_report.binpb" % pdk),
        ],
        main = Label("//ledare/signoff:conformance_test.py"),
        python_version = PYTHON_VERSION,
        deps = [Label("//ledare/signoff:conformance_suite")] + files + estimates,
        **kwargs
    )
