"""The lowering's directories and their order (proposals/layout_in_rust.md,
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
code, with `outside` for the program's binaries), and what the directory
depends on (`dependencies_test`, on a query of its crates' and binaries'
dependencies, and of its tests' own: no directory after it, nothing of the
lowering's package but its formats, nor the layout's drawing or a directory
that the proposal's order places after `routing/`, but for the labels that
`allow` names, each a fixture that a test reads)."""

load("@rules_python//python:py_test.bzl", "py_test")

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
        "lowering_corpus",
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
    "ledare/layout/extraction",
    "ledare/layout/fill",
    "ledare/layout/finish",
    "ledare/layout/golden",
    "ledare/layout/view",
]
DRAWING = ["//ledare/layout:layout", "//ledare/layout:core_extension"]

# The kinds of rule whose dependencies the query reads, all of them: the
# crates, the binaries and CP-SAT's C++ libraries.
KINDS = ["rust_library", "rust_binary", "cc_library"]

# The kinds of test whose own dependencies the query reads, one step: what
# a test names beyond its crate, which the crates' check doesn't see.
TEST_KINDS = ["rust_test", "native_test"]

def lowering_directory(name = "dependencies_test", outside = [], allow = []):
    """The directory's `users` and its `dependencies_test`.

    Of the rules declared above the call, which ends its BUILD file, as the
    test holds.

    Args:
      name: the test's name.
      outside: the packages beyond the lowering that may depend on the
        directory.
      allow: the labels that the directory's tests may name though the
        order forbids them, each a fixture of the lowering's package or a
        later directory that a test reads.
    """
    here = native.package_name().removeprefix(LOWERING + "/")
    after = ORDER[ORDER.index(here) + 1:]
    native.package_group(
        name = "users",
        packages = [
            "//" + LOWERING,
            "//framework_tests/...",
            "//scratch/...",
        ] + ["//%s/%s" % (LOWERING, d) for d in after] + outside,
    )
    rules = native.existing_rules().values()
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
        expression += " + deps(set(%s), 1)" % " ".join(tests)
    native.genquery(
        name = "dependencies",
        testonly = True,
        expression = expression,
        scope = roots + tests,
    )
    arguments = ["--forbid=%s/%s" % (LOWERING, d) for d in after]
    arguments += ["--forbid=" + p for p in AFTER_ROUTING]
    arguments.append("--forbid-exact=" + LOWERING)
    arguments += ["--drawing=" + d for d in DRAWING]
    arguments += ["--allow=" + a for a in FORMATS + allow]
    arguments += ["--kind=" + k for k in KINDS + TEST_KINDS]
    py_test(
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
