# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Repository lint aspects."""

load("@aspect_rules_lint//lint:buildifier.bzl", "lint_buildifier_aspect")
load("@aspect_rules_lint//lint:clang_tidy.bzl", "lint_clang_tidy_aspect")
load("@aspect_rules_lint//lint:eslint.bzl", "lint_eslint_aspect")
load("@aspect_rules_lint//lint:ruff.bzl", "lint_ruff_aspect")

ruff = lint_ruff_aspect(
    binary = Label("//third_party/lint:ruff"),
    configs = [Label("//:pyproject.toml")],
)

buildifier = lint_buildifier_aspect(
    binary = Label("@buildifier_prebuilt//:buildifier"),
)

# JavaScript, a js_library's sources, by ESLint's recommended rules
# (//:eslint.config.mjs), every warning an error.
eslint = lint_eslint_aspect(
    args = ["--max-warnings=0"],
    binary = Label("//third_party/lint:eslint"),
    configs = [Label("//:eslint_config")],
)

# C++ against Google's C++ Style Guide (//:.clang-tidy), tests' too, which
# names the headers that it checks: rules_lint 2.9.0 quotes lint_target_headers'
# filter, which clang-tidy then takes as a file.
clang_tidy = lint_clang_tidy_aspect(
    binary = Label("@llvm_toolchain//:clang-tidy"),
    configs = [Label("//:.clang-tidy")],
    rule_kinds = [
        "cc_binary",
        "cc_library",
        "cc_test",
    ],
)
