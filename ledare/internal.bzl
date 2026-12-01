# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""In-repo packages that may use Ledare's internal targets and .bzl files.

Public API targets and macros meant for downstream Bazel modules declare
`//visibility:public` (`visibility("public")` for .bzl files) explicitly.
"""

visibility("//ledare/...")

INTERNAL = [
    "//ledare/...",
    "//blocks/...",
    # The public API tests in a subpackage must exercise external visibility.
    "//framework_tests/private/...",
    "//tools/format",
    "//scratch/...",
]
