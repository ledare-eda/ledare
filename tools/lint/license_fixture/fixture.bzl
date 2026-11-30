# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A macro-generated private, manual rule that a query can inspect."""

def _fixture_impl(name, visibility):
    native.genrule(
        name = name + "_private",
        srcs = ["BUILD.bazel"],
        outs = [name + ".out"],
        cmd = "exit 1",
        tags = ["manual"],
        target_compatible_with = ["@platforms//:incompatible"],
    )
    native.alias(
        name = name,
        actual = ":" + name + "_private",
        tags = ["manual"],
        visibility = visibility,
    )

fixture = macro(implementation = _fixture_impl)

def _fixture_finalizer_impl(name, visibility):
    native.filegroup(
        name = name,
        srcs = ["fixture.bzl"],
        tags = ["manual"],
        visibility = visibility,
    )

fixture_finalizer = macro(
    implementation = _fixture_finalizer_impl,
    finalizer = True,
)
