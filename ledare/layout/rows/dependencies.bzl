# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""rows/' guard of the proposal's order (proposals/done/layout_in_rust.md, "Its
rules", 1), which rows/ and rows/taps/ each call as their BUILD file's last
statement: the graph of the package's dependencies, of every rule that the
file declares (`existing_rules`, which sees the rules above the call), and
`dependencies_test`, rows/dependencies_test.py, which holds it to the
order, holds the file to ending with the call, so that no rule escapes the
graph, and reads the file's loads."""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")

visibility(["//ledare/layout/rows/..."])

# The kinds of rule whose every dependency the test reads: the crates, the
# binaries and the C++ libraries. Of the others, Python, protos and tests,
# it reads the edges through the package's own targets to the first beyond,
# as their Python reaches the root's extension through every package before
# rows/ until it is ported.
FULL_KINDS = [
    "cc_library",
    "exec_program",
    "rust_binary",
    "rust_library",
    "rust_shared_library",
]

def rows_dependencies(name = "dependencies_test", allow = {}):
    """The package's dependencies' graph and the test that holds it.

    The call ends the BUILD file, as the test holds.

    Args:
      name: the test's name.
      allow: the package's edges of today to what the proposal's order
        places after rows/, `from -> to` (`load -> label` for the file's
        loads), each with its reason; the test fails on any other, and on
        one of these that no longer is.
    """
    package = native.package_name()
    rules = native.existing_rules().values()
    local = sorted(["//%s:%s" % (package, rule["name"]) for rule in rules])
    full = sorted([
        "//%s:%s" % (package, rule["name"])
        for rule in rules
        if rule["kind"] in FULL_KINDS
    ])
    native.genquery(
        name = "dependencies",
        testonly = True,
        expression = "deps(set(%s)) + deps(set(%s), 1)" % (
            " ".join(full),
            " ".join(local),
        ),
        opts = [
            "--output=graph",
            "--nograph:factored",
        ],
        scope = local,
    )
    py_test(
        python_version = PYTHON_VERSION,
        name = name,
        size = "small",
        srcs = ["//ledare/layout/rows:dependencies_test.py"],
        main = "//ledare/layout/rows:dependencies_test.py",
        args = [
            "$(rlocationpath :dependencies)",
            "$(rlocationpath BUILD.bazel)",
            "--package=//" + package,
        ] + ["--declared=" + label for label in local] + [
            # Without spaces, which a test's arguments split at.
            "--allow=" + edge.replace(" -> ", "->")
            for edge in sorted(allow)
        ],
        data = [
            "BUILD.bazel",
            ":dependencies",
        ],
        deps = ["@rules_python//python/runfiles"],
    )
