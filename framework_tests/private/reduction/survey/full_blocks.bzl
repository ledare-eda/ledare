# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Select each specimen's full extraction for the structural survey."""

load("//ledare/spec:simulation.bzl", "RunnerPoolInfo")

visibility("private")

def _full_blocks_impl(ctx):
    blocks = [p[RunnerPoolInfo].unspliced_block_under_test for p in ctx.attr.pools]
    return [DefaultInfo(files = depset(blocks), runfiles = ctx.runfiles(files = blocks))]

full_blocks = rule(
    implementation = _full_blocks_impl,
    attrs = {"pools": attr.label_list(mandatory = True, providers = [RunnerPoolInfo])},
)
