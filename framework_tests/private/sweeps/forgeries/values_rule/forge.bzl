# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A rule of the values' writer that would take a sweep's label, as
ledare.bzl's `_sweep_values` does, which check.sh's case `values_rule` loads,
refused: values_rule.bzl's load visibility is Ledare's packages'."""

load("//ledare:values_rule.bzl", "VALUES_ATTRS", "values_impl")

forged = rule(
    implementation = values_impl,
    attrs = dict(VALUES_ATTRS, sweep = attr.string()),
)
