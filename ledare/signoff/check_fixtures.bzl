# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A check's fixtures (fixture_files.py; proposals/done/layout_in_rust.md, steps
15j and 16j): the files that its package's test-only generator writes as a
build's action, the test that holds the generator's program to contain no
test's judging code, and the golden tests of the reports that the sign-off
program, or a pool check's own program, writes of them (report_goldens.py)."""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:dependency_test.bzl", "no_judging_test")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load("//ledare:single_cpu.bzl", "SINGLE_CPU_ENV")

visibility(INTERNAL)

_DRAWN = ("cells", "circuit", "descriptor")

# The files of a pool check's fixture that its programs read.
_POOLED = ("circuit", "descriptor", "readings", "signoff_file")

def _golden_test(name, package, golden, golden_spdx, args, files):
    """A golden test of a check's reports (report_goldens.py).

    Args:
      name: the test's name.
      package: the package that declares it.
      golden: the golden file, of the package, that it holds them to.
      golden_spdx: the optional label of its SPDX notice.
      args: its arguments beside the golden file, its source and its label.
      files: the reports, which it reads.
    """
    target = "//%s:%s" % (package, name)
    py_test(
        python_version = PYTHON_VERSION,
        name = name,
        size = "small",
        srcs = ["//ledare/signoff:report_goldens.py"],
        main = "//ledare/signoff:report_goldens.py",
        args = [
            "--golden=$(rlocationpath %s)" % golden,
            "--source=%s/%s" % (package, golden),
            "--target=" + target,
        ] + (["--spdx-header=$(rlocationpath %s)" % golden_spdx] if golden_spdx else []) + args,
        data = [golden] + ([golden_spdx] if golden_spdx else []) + files,
        tags = ["layout_golden"],
        deps = ["//ledare/signoff:report_goldens"],
    )

def check_fixtures(
        name,
        check,
        generator,
        drawn = {},
        circuits = {},
        reports = [],
        circuit_reports = [],
        catalogues = [],
        bins = [],
        descriptors = [],
        answers = [],
        hazards = None,
        records = [],
        pooled = {},
        pooled_cells = {},
        pool_reports = {},
        messages = {},
        golden_spdx = None,
        visibility = ["//visibility:private"]):
    """A check's fixtures, with their generator's test and their reports'.

    The fixtures of the check `check`, its package's name, which the
    test-only py_binary `generator`, private to the package, writes
    (fixture_files.py), in a genrule private to the package, which keeps to
    one CPU as every action does, as a pool check's generator may simulate
    in its process.

    Args:
      name: the genrule's name, whose files are `fixtures/<file>`.
      check: the check, as its package and hazard are named.
      generator: the generator's label.
      drawn: by each case, the PDKs on which its cells, circuit and
        descriptor are written, `fixtures/<case>_<pdk>.<part>.binpb`.
      circuits: by each case of a circuit alone, the PDKs on which its
        circuit is written, `fixtures/<case>_<pdk>.circuit.binpb`.
      reports: the fixtures, `<case>_<pdk>`, whose reports the program
        writes, `fixtures/<case>_<pdk>.report.binpb`, the part of which that
        the package's checks write the golden test
        `<check>_reports_golden_test` holds to
        `testdata/<check>_reports_golden.txtpb`, in this order.
      circuit_reports: the fixtures whose circuits' reports the program
        writes, `fixtures/<case>_<pdk>.circuit_report.binpb`, which the
        golden test holds as `<case>_<pdk>:circuit`, after `reports`.
      catalogues: the PDKs whose catalogues of sign-off answers are written,
        `fixtures/<pdk>.signoff.binpb`.
      bins: the PDKs whose models' bins are written,
        `fixtures/<pdk>.bins.binpb`.
      descriptors: the PDKs whose descriptors are written,
        `fixtures/<pdk>.pdk.binpb`.
      answers: the PDKs whose catalogues filled from Ledare's estimates are
        written, `fixtures/<pdk>.answers.binpb`.
      hazards: the hazards of the package's checks, by their fields of
        `HazardAnswers`, whose part of each report the golden test holds; by
        default `check`; none, `[]`, of fixtures whose records alone the
        golden test holds.
      records: the fields of the report that the package's checks write,
        which the golden test holds whole.
      pooled: by each case of a pool check's fixture, the PDKs on which the
        files that its programs read are written, its circuit, descriptor,
        readings and the PDK's sign-off file that it is measured by,
        `fixtures/<case>_<pdk>.<part>.binpb`.
      pooled_cells: by each case of `pooled` whose check reads the layout's
        cells too, the PDKs on which its cells are written,
        `fixtures/<case>_<pdk>.cells.binpb`.
      pool_reports: by each hazard of a pool check whose program the
        generator runs, the fixtures, `<case>_<pdk>`, whose reports it
        writes, `fixtures/<case>_<pdk>.<hazard>_report.binpb`, each of
        which the golden test `<check>_pool_reports_golden_test` holds
        whole to `testdata/<check>_pool_reports_golden.txtpb`, the
        hazards in their order and each one's fixtures in theirs.
      messages: by each hazard of `pool_reports`, the type of the reports
        that its program writes, its full name, of a field of
        report_golden.proto's `ReportGolden`, so that the golden test holds
        the reports of several checks' programs, each in its type's field;
        given to the generator too, which refuses one that isn't its
        program's (fixture_files.py's `Program.report`), so that two
        hazards' types swapped fail the build.
      golden_spdx: Optional label of a `golden_spdx_header` target whose
        notice is written into each report golden.
      visibility: the genrule's visibility, the package's own by default,
        or with the packages whose tests read the fixtures too, as the
        electromigration check's crate's tests read its program's fixtures
        from the framework's package (//ledare/signoff/electromigration).
    """
    package = native.package_name()
    outs = ["fixtures/%s_%s.%s.binpb" % (case, pdk, part) for case, pdks in drawn.items() for pdk in pdks for part in _DRAWN]
    outs += ["fixtures/%s_%s.circuit.binpb" % (case, pdk) for case, pdks in circuits.items() for pdk in pdks]
    outs += ["fixtures/%s.report.binpb" % report for report in reports]
    outs += ["fixtures/%s.circuit_report.binpb" % report for report in circuit_reports]
    outs += ["fixtures/%s.signoff.binpb" % pdk for pdk in catalogues]
    outs += ["fixtures/%s.bins.binpb" % pdk for pdk in bins]
    outs += ["fixtures/%s.pdk.binpb" % pdk for pdk in descriptors]
    outs += ["fixtures/%s.answers.binpb" % pdk for pdk in answers]
    outs += ["fixtures/%s_%s.%s.binpb" % (case, pdk, part) for case, pdks in pooled.items() for pdk in pdks for part in _POOLED]
    outs += ["fixtures/%s_%s.cells.binpb" % (case, pdk) for case, pdks in pooled_cells.items() for pdk in pdks]
    pool_files = ["fixtures/%s.%s_report.binpb" % (fixture, hazard) for hazard, fixtures in pool_reports.items() for fixture in fixtures]
    outs += pool_files
    untyped = [hazard for hazard in pool_reports if hazard not in messages]
    if untyped:
        fail("check_fixtures: the type of the reports of %s, `messages`, is required with `pool_reports`" % ", ".join(untyped))
    native.genrule(
        name = name,
        testonly = True,
        outs = outs,
        cmd = " ".join(["%s=%s" % item for item in sorted(SINGLE_CPU_ENV.items())] + [
            "$(execpath %s)" % generator,
        ] + ["--message=%s=%s" % (hazard, messages[hazard]) for hazard in pool_reports] + [
            "$(OUTS)",
        ]),
        tools = [generator],
        # The package's own unless given: `testonly` alone lets any
        # test-only target depend on a fixture, a block's sign-off report
        # among them.
        visibility = visibility,
    )

    # The generator is an action's program, so it may contain no test's
    # judging code (decisions/signoff.md, "No action's program contains
    # a test's judging code").
    no_judging_test(
        name = name + "_judging_imports_test",
        size = "small",
        actions = [":" + name],
    )
    if pool_files:
        names = ["%s:%s" % (fixture, hazard) for hazard, fixtures in pool_reports.items() for fixture in fixtures]
        _golden_test(
            name = check + "_pool_reports_golden_test",
            package = package,
            golden = "testdata/%s_pool_reports_golden.txtpb" % check,
            golden_spdx = golden_spdx,
            args = ["--message=%s=%s" % (hazard, messages[hazard]) for hazard in pool_reports] + [
                "--report=%s=$(rlocationpath %s)" % (report, file)
                for report, file in zip(names, pool_files)
            ],
            files = pool_files,
        )
    files = ["fixtures/%s.report.binpb" % report for report in reports]
    files += ["fixtures/%s.circuit_report.binpb" % report for report in circuit_reports]
    names = reports + ["%s:circuit" % report for report in circuit_reports]
    if not files:
        return
    _golden_test(
        name = check + "_reports_golden_test",
        package = package,
        golden = "testdata/%s_reports_golden.txtpb" % check,
        golden_spdx = golden_spdx,
        args = ["--hazard=" + hazard for hazard in ([check] if hazards == None else hazards)] + [
            "--record=" + record
            for record in records
        ] + [
            "--report=%s=$(rlocationpath %s)" % (report, file)
            for report, file in zip(names, files)
        ],
        files = files,
    )
