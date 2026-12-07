# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Opt-in parity test rule holding a spec check pool's Rust
`block_under_test_rust.binpb` (`OutputGroupInfo.rust_block_under_test`)
byte-for-byte equal to its Python `block_under_test.binpb`
(`RunnerPoolInfo.block_under_test`), without running any simulation of the
pool (`docs/proposals/block_under_test_in_rust.md`, step 1)."""

load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:runfiles.bzl", "rlocationpath")
load("//ledare:single_cpu.bzl", "SINGLE_CPU_ENV")
load("//ledare/spec:simulation.bzl", "RunnerPoolInfo")

visibility(INTERNAL)

# Compatible only when `--//ledare/spec/dut:parity_tests` is True (turned on by
# Ledare's own `.bazelrc`), so downstream repositories upgrading Ledare during
# step 1 skip the parity tests as incompatible rather than running them.
PARITY_COMPATIBLE = select({
    Label("//ledare/spec/dut:parity_tests_enabled"): [],
    "//conditions:default": [Label("@platforms//:incompatible")],
})

def _block_under_test_parity_test_impl(ctx):
    pool = ctx.attr.pool
    python_file = pool[RunnerPoolInfo].block_under_test
    output_groups = pool[OutputGroupInfo]
    if not hasattr(output_groups, "rust_block_under_test"):
        fail("%s: pool %s has no `rust_block_under_test` output group" % (ctx.label, pool.label))
    rust_files = output_groups.rust_block_under_test.to_list()
    if len(rust_files) != 1:
        fail("%s: expected 1 file in `rust_block_under_test`, got %d" % (ctx.label, len(rust_files)))
    rust_file = rust_files[0]

    program = ctx.executable._program
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = program, is_executable = True)

    runfiles = ctx.runfiles(files = [python_file, rust_file]).merge(
        ctx.attr._program[DefaultInfo].default_runfiles,
    )
    return [
        DefaultInfo(
            executable = executable,
            runfiles = runfiles,
        ),
        RunEnvironmentInfo(
            environment = dict(
                SINGLE_CPU_ENV,
                PARITY_POOL = str(pool.label),
                PARITY_PYTHON = rlocationpath(ctx, python_file),
                PARITY_RUST = rlocationpath(ctx, rust_file),
            ),
        ),
    ]

_block_under_test_parity_test = rule(
    implementation = _block_under_test_parity_test_impl,
    test = True,
    attrs = {
        "pool": attr.label(mandatory = True, providers = [RunnerPoolInfo]),
        "_program": attr.label(
            default = Label("//ledare/spec/dut:parity"),
            executable = True,
            cfg = "target",
        ),
    },
)

def block_under_test_parity_test(name, pool, size = "small", tags = [], visibility = None):
    """Asserts that `pool`'s Python and Rust `BlockUnderTest` files match byte for byte.

    Only builds the two `BlockUnderTest` actions (never planning, compiling, or
    simulating the pool). Skipped as incompatible unless
    `--//ledare/spec/dut:parity_tests` is True.

    Args:
      name: Name of the test target.
      pool: Label of a `spec_pool` target providing `RunnerPoolInfo` and
        `OutputGroupInfo.rust_block_under_test`.
      size: Bazel test size (default `"small"`).
      tags: Optional Bazel tags for the test target.
      visibility: Visibility for the test target.
    """
    _block_under_test_parity_test(
        name = name,
        pool = pool,
        size = size,
        tags = tags,
        target_compatible_with = PARITY_COMPATIBLE,
        visibility = visibility,
    )
