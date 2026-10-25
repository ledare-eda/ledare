"""What may depend on a block's targets, which //ic/blocks:users names as
a package group and a .bzl file of blocks' values as its load visibility:
other blocks, the framework's tests that need real blocks
(ic/framework_tests), and scratch code. Ledare itself never does
(decisions/blocks.md, "Tests of Ledare that need real blocks are in
ic/framework_tests")."""

visibility("//ic/blocks/...")

USERS = [
    "//ic/blocks/...",
    "//ic/framework_tests/...",
    "//scratch/...",
]
