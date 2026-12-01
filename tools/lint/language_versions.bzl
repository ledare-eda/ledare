# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Enforce explicit language versions on repository-owned executable rules."""

load("//ledare:language_versions.bzl", "PYTHON_VERSION", "RUST_EDITION")

_REPOSITORY = Label("//:MODULE.bazel").repo_name
_PYTHON = ["py_binary", "py_test"]
_RUST = ["rust_binary", "rust_library", "rust_proc_macro", "rust_shared_library", "rust_static_library", "rust_test"]

def language_version_problem(kind, attributes):
    """Return the policy violation for a rule's resolved attributes, or None."""
    if kind in _PYTHON:
        attribute, expected = "python_version", PYTHON_VERSION
    elif kind in _RUST:
        attribute, expected = "edition", RUST_EDITION
    else:
        return None
    actual = getattr(attributes, attribute, "")
    if actual == expected:
        return None
    return "%s must be %r from //ledare:language_versions.bzl; got %r" % (attribute, expected, actual)

def _language_versions_impl(target, ctx):
    # External dependencies choose their own languages. The DRC package is
    # independently usable and owns its configuration, even in this repository.
    if target.label.repo_name != _REPOSITORY or ctx.rule == None:
        return []
    package = target.label.package
    if package == "third_party/drc" or package.startswith("third_party/drc/"):
        return []
    problem = language_version_problem(ctx.rule.kind, ctx.rule.attr)
    if problem:
        fail("%s: %s" % (target.label, problem))
    return []

language_versions = aspect(
    implementation = _language_versions_impl,
    attr_aspects = ["*"],
)

def _module_language_versions_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [ctx.file.module.path, PYTHON_VERSION, report.path],
        inputs = [ctx.file.module],
        outputs = [report],
        mnemonic = "ModuleLanguageVersions",
        progress_message = "Checking MODULE.bazel's Python registration",
    )
    return [
        DefaultInfo(files = depset([report])),
        OutputGroupInfo(rules_lint_human = depset([report])),
    ]

module_language_versions = rule(
    implementation = _module_language_versions_impl,
    attrs = {
        "module": attr.label(allow_single_file = True, mandatory = True),
        "_checker": attr.label(
            default = "//tools/lint:module_language_versions_tool",
            executable = True,
            cfg = "exec",
        ),
    },
)
