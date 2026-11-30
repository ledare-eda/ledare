# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""What may depend on a block's targets, which //blocks:users names as
a package group and a .bzl file of blocks' values as its load visibility:
other blocks, the framework's tests that need real blocks
(framework_tests), and scratch code. Ledare itself never does
(decisions/blocks.md, "Tests of Ledare that need real blocks are in
framework_tests")."""

visibility("//blocks/...")

USERS = [
    "//blocks/...",
    "//framework_tests/private/...",
    "//scratch/...",
]
