# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A rule that would return LedareBlockInfo with a sweep's label, which
check.sh's case `provider` loads, refused: block_info.bzl's load visibility
is Ledare's packages'."""

load("//ledare:block_info.bzl", "LedareBlockInfo")

def _forged_impl(ctx):
    return [LedareBlockInfo(block = str(ctx.label), sweep = "@@//framework_tests/private/sweeps:own")]

forged = rule(implementation = _forged_impl)
