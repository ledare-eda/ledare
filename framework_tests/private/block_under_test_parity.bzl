# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test rule holding a spec check's Rust `block_under_test_rust.binpb`
(`OutputGroupInfo.rust_block_under_test`) byte-for-byte equal to its Python
`block_under_test.binpb` (`RunnerPoolInfo.block_under_test`), without
running any simulation of the pool."""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load("//ledare/spec:simulation.bzl", "RunnerPoolInfo")

def _pool_block_under_test_pair_impl(ctx):
    pool = ctx.attr.pool
    python_file = pool[RunnerPoolInfo].block_under_test
    output_groups = pool[OutputGroupInfo]
    if not hasattr(output_groups, "rust_block_under_test"):
        fail("%s: pool %s has no `rust_block_under_test` output group" % (ctx.label, pool.label))
    rust_files = output_groups.rust_block_under_test.to_list()
    if len(rust_files) != 1:
        fail("%s: expected 1 file in `rust_block_under_test`, got %d" % (ctx.label, len(rust_files)))
    files = [python_file, rust_files[0]]
    return [
        DefaultInfo(
            files = depset(files),
            runfiles = ctx.runfiles(files = files),
        ),
    ]

_pool_block_under_test_pair = rule(
    implementation = _pool_block_under_test_pair_impl,
    attrs = {
        "pool": attr.label(mandatory = True, providers = [RunnerPoolInfo]),
    },
)

def block_under_test_parity_test(name, pool, size = "small", tags = []):
    """Asserts that `pool`'s Python and Rust `BlockUnderTest` files match byte for byte.

    Only builds the two `BlockUnderTest` actions (never planning, compiling, or
    simulating the pool).

    Args:
      name: Name of the `py_test` target.
      pool: Label of a `spec_pool` target providing `RunnerPoolInfo` and
        `OutputGroupInfo.rust_block_under_test`.
      size: Bazel test size (default `"small"`).
      tags: Optional Bazel tags for the test target.
    """
    pair = name + "_files"
    _pool_block_under_test_pair(
        name = pair,
        pool = pool,
        tags = ["manual"],
        testonly = True,
    )
    py_test(
        name = name,
        size = size,
        srcs = ["block_under_test_parity_test.py"],
        args = [
            "--pool=" + str(pool),
            "$(rlocationpaths :%s)" % pair,
        ],
        data = [":" + pair],
        main = "block_under_test_parity_test.py",
        python_version = PYTHON_VERSION,
        tags = tags,
        deps = [
            "//ledare/spec/dut:dut_py_pb2",
            "//third_party/python:protobuf",
            "@rules_python//python/runfiles",
        ],
    )
