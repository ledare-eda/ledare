# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""In-repo packages that may use Ledare's internal targets and .bzl files.

Public API targets and macros meant for downstream Bazel modules declare
`//visibility:public` (`visibility("public")` for .bzl files) explicitly.
"""

visibility("//ledare/...")

INTERNAL = [
    "//ledare/...",
    # Legacy block packages whose own tests still use internal targets, until
    # public testonly facades serve them.
    # New blocks must not be added here: blocks outside INTERNAL (such as
    # //blocks/buck_stage, //blocks/buffer, //blocks/cdac,
    # //blocks/current_mirror, //blocks/dac_comparator,
    # //blocks/folded_cascode, //blocks/inverter, //blocks/power_switch,
    # //blocks/preamp, //blocks/rc_lowpass, //blocks/resistor_preamp and
    # //blocks/voltage_divider) guard Ledare's public block-authoring surface
    # directly.
    "//blocks/current_dac",
    "//blocks/double_tail",
    "//blocks/miller_ota",
    "//blocks/mirror_bank",
    "//blocks/ota",
    "//blocks/strongarm",
    # The public API tests in a subpackage must exercise external visibility.
    "//framework_tests/private/...",
    "//tools/format",
    "//scratch/...",
]
