# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Version policy for missing, stale and generated rule attributes."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load("//ledare:language_versions.bzl", "PYTHON_VERSION", "RUST_EDITION")
load(":language_versions.bzl", "language_version_problem")

def _policy_impl(ctx):
    env = unittest.begin(ctx)
    for kind in ["py_binary", "py_test"]:
        asserts.equals(env, None, language_version_problem(kind, struct(python_version = PYTHON_VERSION)))
        for attributes in [struct(), struct(python_version = ""), struct(python_version = "2.7")]:
            problem = language_version_problem(kind, attributes)
            asserts.true(env, problem != None)
            asserts.true(env, "python_version" in problem)
    for kind in ["rust_binary", "rust_library", "rust_proc_macro", "rust_shared_library", "rust_static_library", "rust_test"]:
        asserts.equals(env, None, language_version_problem(kind, struct(edition = RUST_EDITION)))
        for attributes in [struct(), struct(edition = ""), struct(edition = "2015")]:
            problem = language_version_problem(kind, attributes)
            asserts.true(env, problem != None)
            asserts.true(env, "edition" in problem)
    for kind in ["py_library", "proto_library", "cc_library", "rust_prost_library", "alias"]:
        asserts.equals(env, None, language_version_problem(kind, struct()))
    return unittest.end(env)

# Small analysis-only policy test; no compiler or simulator is run.
language_versions_test = unittest.make(_policy_impl)
