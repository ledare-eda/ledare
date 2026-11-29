# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The lowering's Rust rules: rules_rust's, with the package's rustc flags.

Every crate of the lowering's package, its libraries', binaries' and tests',
builds with overflow checks (`-Coverflow-checks=on`), so that an overflow
past a crate's types faults rather than wraps
(proposals/done/lowering_in_rust.md, "Exactness"); a flag on a binary or a
test doesn't reach its dependencies, so each crate takes it. The package's
BUILD.bazel loads these in place of rules_rust's, so that a new crate can't
leave the flags out. The generated protobuf crates (`buffa_rust_library`)
hold no arithmetic of the lowering's and keep their rule's flags."""

load(
    "@rules_rust//rust:defs.bzl",
    _rust_binary = "rust_binary",
    _rust_library = "rust_library",
    _rust_test = "rust_test",
)

# The rustc flags of every crate of the package.
RUSTC_FLAGS = ["-Coverflow-checks=on"]

def rust_library(name, rustc_flags = [], **kwargs):
    _rust_library(name = name, rustc_flags = RUSTC_FLAGS + rustc_flags, **kwargs)

def rust_binary(name, rustc_flags = [], **kwargs):
    _rust_binary(name = name, rustc_flags = RUSTC_FLAGS + rustc_flags, **kwargs)

def rust_test(name, rustc_flags = [], **kwargs):
    _rust_test(name = name, rustc_flags = RUSTC_FLAGS + rustc_flags, **kwargs)
