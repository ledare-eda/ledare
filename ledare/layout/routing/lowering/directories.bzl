# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The lowering's directories and their order (proposals/done/layout_in_rust.md,
step 9, and "The directory structure", "The lowering's directories").

The lowering's crates are in directories by group, each a Bazel package
under the lowering's, in this order: `testing/`, the tests' helpers that
the crates' tests compile in; `values/`, the values that the passes read
and write; `solve/`, CP-SAT and the solves; `rules/`, the rules' crates;
`passes/`, the passes; and `program/`, what assembles them and the
binaries. A directory depends only on those before it, and on the
lowering's package itself only for its formats, its protos (`FORMATS`); the
package holds those, the Python and the tests above every directory.

`lowering_directory()`, the last statement of each directory's BUILD file,
says so: who may depend on the directory (its `users`, the directories
after it, the lowering's package, and the framework's tests and scratch
code; an executable that callers beyond the lowering run says so in its
own visibility), and what the directory depends on (`dependencies_test`, on
a query of its crates' and binaries' dependencies, and of its tests' own,
through the directory's own targets: no directory after it, nothing of the
lowering's package but its formats, nor the layout's drawing or a directory
that the proposal's order places after `routing/`, but for the fixtures
that `allow` names and a test's own `edges`)."""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")

visibility(["//ledare/layout/routing/lowering/..."])

LOWERING = "ledare/layout/routing/lowering"

# The directories, in their order.
ORDER = ["testing", "values", "solve", "rules", "passes", "program"]

# The lowering's formats, which a directory may depend on: each schema's
# file, its proto_library, and its generated Rust and Python bindings.
FORMATS = [
    "//%s:%s%s" % (LOWERING, schema, suffix)
    for schema in [
        "array_conformance",
        "lowering",
        "metric_cases",
        "metric_corpus",
        "metric_expectations",
        "trace",
    ]
    for suffix in [".proto", "_proto", "_py_pb2", "_rust_proto", "_rust_proto_rs"]
]

# The directories of the layout's library that the proposal's order places
# after `routing/`, and the package root's drawing (`Layout` and the
# extension), on neither of which the lowering depends.
AFTER_ROUTING = [
    "ledare/layout/draw",
    "ledare/toolbox/extraction",
    "ledare/layout/fill",
    "ledare/layout/finish",
    "ledare/layout/golden",
    # What people and agents look at, the layout's viewer among them
    # (commit c320a6cff), which the proposal's `view/` became.
    "ledare/view",
]
DRAWING = ["//ledare/layout:layout", "//ledare/layout:core_extension"]

# The kinds of rule whose dependencies the query reads, all of them: the
# crates, the binaries and CP-SAT's C++ libraries.
KINDS = ["rust_library", "rust_binary", "cc_library"]

# The kinds of test whose own dependencies the query reads: what a test
# names beyond its crate, which the crates' check doesn't see, through the
# directory's own targets (a filegroup that forwards a fixture, say) to the
# first target beyond the package, where `allow` names the fixtures.
TEST_KINDS = ["rust_test", "native_test"]

def lowering_directory(name = "dependencies_test", allow = [], edges = {}):
    """The directory's `users` and its `dependencies_test`.

    Of the rules declared above the call, which ends its BUILD file, as the
    test holds.

    Args:
      name: the test's name.
      allow: the labels that the directory's tests may name though the
        order forbids them, each a fixture of the lowering's package that a
        test reads.
      edges: of a test of the directory, by name, the labels that it alone
        may name though the order forbids them: no other target of the
        directory may.
    """
    here = native.package_name().removeprefix(LOWERING + "/")
    after = ORDER[ORDER.index(here) + 1:]
    native.package_group(
        name = "users",
        packages = [
            "//" + LOWERING,
            "//framework_tests/private/...",
            "//scratch/...",
        ] + ["//%s/%s" % (LOWERING, d) for d in after],
    )
    rules = native.existing_rules().values()
    local = sorted(["//%s:%s" % (native.package_name(), rule["name"]) for rule in rules])
    roots = sorted([
        "//%s:%s" % (native.package_name(), rule["name"])
        for rule in rules
        if rule["kind"] in KINDS
    ])
    tests = sorted([
        "//%s:%s" % (native.package_name(), rule["name"])
        for rule in rules
        if rule["kind"] in TEST_KINDS
    ])
    expression = "deps(set(%s))" % " ".join(roots)
    if tests:
        # The directory's own targets that its tests reach, and what each
        # names, one step, beyond them.
        reached = "deps(set(%s)) intersect set(%s)" % (" ".join(tests), " ".join(local))
        excepted = ["//%s:%s" % (native.package_name(), t) for t in sorted(edges)]
        if excepted:
            reached = "(%s) except set(%s)" % (reached, " ".join(excepted))
        expression += " + deps(%s, 1)" % reached

        # A test's own edges, but for those that `edges` gives it.
        for test in sorted(edges):
            expression += " + (deps(//%s:%s, 1) except set(%s))" % (
                native.package_name(),
                test,
                " ".join(edges[test]),
            )
    native.genquery(
        name = "dependencies",
        testonly = True,
        expression = expression,
        # Every rule of the package, which the expression names.
        scope = local,
    )
    arguments = ["--forbid=%s/%s" % (LOWERING, d) for d in after]
    arguments += ["--forbid=" + p for p in AFTER_ROUTING]
    arguments.append("--forbid-exact=" + LOWERING)
    arguments += ["--drawing=" + d for d in DRAWING]
    arguments += ["--allow=" + a for a in FORMATS + allow]
    arguments += ["--kind=" + k for k in KINDS + TEST_KINDS]
    py_test(
        python_version = PYTHON_VERSION,
        name = name,
        size = "small",
        srcs = ["//%s/testing:dependencies_test.py" % LOWERING],
        main = "//%s/testing:dependencies_test.py" % LOWERING,
        args = [
            "$(rlocationpath :dependencies)",
            "$(rlocationpath BUILD.bazel)",
            "--package=//" + native.package_name(),
        ] + arguments,
        data = [
            "BUILD.bazel",
            ":dependencies",
        ],
        deps = ["@rules_python//python/runfiles"],
    )
