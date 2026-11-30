# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Packages that may use Ledare's targets and loadable .bzl files."""

visibility("//ledare/...")

USERS = [
    "//ledare/...",
    "//blocks/...",
    # The public API tests in a subpackage must exercise external visibility.
    "//framework_tests/private/...",
    "//tools/format",
    "//scratch/...",
]
