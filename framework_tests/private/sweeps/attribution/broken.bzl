# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A target whose analysis fails, saying why: what stands in for a sweep's
report, or a variant's own target, whose analysis fails."""

visibility(["//framework_tests/private/sweeps/attribution/..."])

def _broken_impl(ctx):
    fail(ctx.attr.reason)

broken = rule(
    implementation = _broken_impl,
    attrs = {"reason": attr.string(mandatory = True)},
)
