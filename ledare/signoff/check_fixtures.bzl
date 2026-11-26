"""A check's fixtures (fixture_files.py; proposals/layout_in_rust.md, step
15j): the files that its package's test-only generator writes as a build's
action, the test that holds the generator's program to contain no test's
judging code, and the golden test of the reports that the sign-off program
writes of them (report_goldens.py)."""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:dependency_test.bzl", "no_judging_test")
load("//ledare:users.bzl", "USERS")

visibility(USERS)

_DRAWN = ("cells", "circuit", "descriptor")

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
        records = []):
    """A check's fixtures, with their generator's test and their reports'.

    The fixtures of the check `check`, its package's name, which the
    test-only py_binary `generator`, private to the package, writes
    (fixture_files.py), in a genrule private to the package.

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
        `Signoff`, whose part of each report the golden test holds; by
        default `check`.
      records: the fields of the report that the package's checks write,
        which the golden test holds whole.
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
    native.genrule(
        name = name,
        testonly = True,
        outs = outs,
        cmd = "$(execpath %s) $(OUTS)" % generator,
        tools = [generator],
        # The package's own: `testonly` alone lets any test-only target
        # depend on a fixture, a block's sign-off report among them.
        visibility = ["//visibility:private"],
    )

    # The generator is an action's program, so it may contain no test's
    # judging code (decisions/verification.md, "No action's program contains
    # a test's judging code").
    no_judging_test(
        name = name + "_judging_imports_test",
        size = "small",
        actions = [":" + name],
    )
    files = ["fixtures/%s.report.binpb" % report for report in reports]
    files += ["fixtures/%s.circuit_report.binpb" % report for report in circuit_reports]
    names = reports + ["%s:circuit" % report for report in circuit_reports]
    if not files:
        return
    golden = "testdata/%s_reports_golden.txtpb" % check
    target = "//%s:%s_reports_golden_test" % (package, check)
    py_test(
        name = check + "_reports_golden_test",
        size = "small",
        srcs = ["//ledare/signoff:report_goldens.py"],
        main = "//ledare/signoff:report_goldens.py",
        args = [
            "--golden=$(rlocationpath %s)" % golden,
            "--source=%s/%s" % (package, golden),
            "--target=" + target,
        ] + ["--hazard=" + hazard for hazard in (hazards or [check])] + [
            "--record=" + record
            for record in records
        ] + [
            "--report=%s=$(rlocationpath %s)" % (report, file)
            for report, file in zip(names, files)
        ],
        data = [golden] + files,
        tags = ["layout_golden"],
        deps = ["//ledare/signoff:report_goldens"],
    )
