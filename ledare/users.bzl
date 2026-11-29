# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Packages that may use Ledare's targets and loadable .bzl files."""

visibility("//ledare/...")

USERS = [
    "//ledare/...",
    "//blocks/...",
    "//framework_tests/...",
    "//tools/format",
    "//scratch/...",
]
