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

def check_fixtures(name, check, generator, drawn = {}, reports = [], catalogues = [], hazards = None, records = []):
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
      reports: the fixtures, `<case>_<pdk>`, whose reports the program
        writes, `fixtures/<case>_<pdk>.report.binpb`, the part of which that
        the package's checks write the golden test
        `<check>_reports_golden_test` holds to
        `testdata/<check>_reports_golden.txtpb`, in this order.
      catalogues: the PDKs whose catalogues of sign-off answers are written,
        `fixtures/<pdk>.signoff.binpb`.
      hazards: the hazards of the package's checks, by their fields of
        `Signoff`, whose part of each report the golden test holds; by
        default `check`.
      records: the fields of the report that the package's checks write,
        which the golden test holds whole.
    """
    package = native.package_name()
    outs = ["fixtures/%s_%s.%s.binpb" % (case, pdk, part) for case, pdks in drawn.items() for pdk in pdks for part in _DRAWN]
    outs += ["fixtures/%s.report.binpb" % report for report in reports]
    outs += ["fixtures/%s.signoff.binpb" % pdk for pdk in catalogues]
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
    if not reports:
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
            "--report=%s=$(rlocationpath fixtures/%s.report.binpb)" % (report, report)
            for report in reports
        ],
        data = [golden] + ["fixtures/%s.report.binpb" % report for report in reports],
        tags = ["layout_golden"],
        deps = ["//ledare/signoff:report_goldens"],
    )
