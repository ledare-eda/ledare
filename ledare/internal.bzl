# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""In-repo packages that may use Ledare's internal targets and .bzl files.

Public API targets and macros meant for downstream Bazel modules declare
`//visibility:public` (`visibility("public")` for .bzl files) explicitly.
"""

visibility("//ledare/...")

INTERNAL = [
    "//ledare/...",
    # No package under //blocks is here, so the blocks guard Ledare's public
    # block-authoring surface directly. A block's test or tool that needs
    # Ledare's internals lives in //framework_tests/private/... instead.
    # The public API tests in a subpackage must exercise external visibility.
    "//framework_tests/private/...",
    "//tools/format",
    "//scratch/...",
]
