# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Looks as Bazel targets, for any package to load: `ledare_look`, a look's
file checked against its block, and later its tables (proposals/looks.md,
step 3). It is defined in //ledare (ledare/look.bzl), beside ledare.bzl, so
that the labels of a block's private pools that it derives are checked from
there, as a sweep's are.

    load("@ledare//ledare/spec/look:look.bzl", "ledare_look")
"""

load("//ledare:look.bzl", _ledare_look = "ledare_look")

visibility("public")

ledare_look = _ledare_look
