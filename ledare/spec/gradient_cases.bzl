# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The gradient case order, which the expectation core reads as a generated
Rust constant, by which the runner plans a population and reduces it."""

load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)
GRADIENT_CASES = tuple([
    (parameter, polarity, axis, sign)
    for parameter in ("threshold", "current_factor")
    for polarity in ("nmos", "pmos")
    for axis in ("x", "y")
    for sign in (1.0, -1.0)
])

def _gradient_cases_rust_impl(ctx):
    # An expression, an array of the cases' tuples, which Starlark's repr
    # writes as Rust reads them: the crate includes it (gradients.rs,
    # `CASES`).
    ctx.actions.write(ctx.outputs.out, """\
// Generated from gradient_cases.bzl; keep measurement order stable.
[
""" + "".join(["    " + repr(case) + ",\n" for case in GRADIENT_CASES]) + "]\n")
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

gradient_cases_rust = rule(
    implementation = _gradient_cases_rust_impl,
    outputs = {"out": "%{name}.rs"},
)
