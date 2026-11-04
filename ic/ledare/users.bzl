"""Packages that may use Ledare's targets and loadable .bzl files."""

visibility("//ic/ledare/...")

USERS = [
    "//ic/ledare/...",
    "//ic/blocks/...",
    "//ic/framework_tests/...",
    "//tools/format",
    "//scratch/...",
]
