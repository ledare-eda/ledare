# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""In-repo packages that may use Ledare's internal targets and .bzl files.

Public API targets and macros meant for downstream Bazel modules declare
`//visibility:public` (`visibility("public")` for .bzl files) explicitly.
"""

visibility("//ledare/...")

INTERNAL = [
    "//ledare/...",
    # Legacy block packages with remaining internal tests or ad-hoc study
    # scripts (being drained into //framework_tests/private/... or public APIs).
    # New blocks must not be added here: blocks outside INTERNAL (such as
    # //blocks/current_mirror and //blocks/dac_comparator) guard Ledare's public
    # block-authoring surface directly.
    "//blocks",
    "//blocks/buck_stage",
    "//blocks/buffer",
    "//blocks/cdac",
    "//blocks/current_dac",
    "//blocks/double_tail",
    "//blocks/folded_cascode",
    "//blocks/inverter",
    "//blocks/miller_ota",
    "//blocks/mirror_bank",
    "//blocks/ota",
    "//blocks/power_switch",
    "//blocks/preamp",
    "//blocks/rc_lowpass",
    "//blocks/resistor_preamp",
    "//blocks/strongarm",
    "//blocks/voltage_divider",
    # The public API tests in a subpackage must exercise external visibility.
    "//framework_tests/private/...",
    "//tools/format",
    "//scratch/...",
]
