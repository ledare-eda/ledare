"""The gradient case order, which spec.py reads as a generated Python constant."""

load("//ic/ledare:users.bzl", "USERS")

visibility(USERS)
GRADIENT_CASES = tuple([
    (parameter, polarity, axis, sign)
    for parameter in ("threshold", "current_factor")
    for polarity in ("nmos", "pmos")
    for axis in ("x", "y")
    for sign in (1.0, -1.0)
])

def _gradient_cases_python_impl(ctx):
    ctx.actions.write(ctx.outputs.out, """\
# Generated from gradient_cases.bzl; keep measurement order stable.
from typing import Literal

GRADIENT_CASES: tuple[
    tuple[Literal["threshold", "current_factor"], Literal["nmos", "pmos"], str, float], ...
] = (
""" + "".join(["    " + repr(case) + ",\n" for case in GRADIENT_CASES]) + ")\n")
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

gradient_cases_python = rule(
    implementation = _gradient_cases_python_impl,
    outputs = {"out": "%{name}.py"},
)
