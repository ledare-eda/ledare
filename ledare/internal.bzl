# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""In-repo packages that may use Ledare's internal targets and .bzl files.

Public API targets and macros meant for downstream Bazel modules declare
`//visibility:public` (`visibility("public")` for .bzl files) explicitly.
"""

visibility("//ledare/...")

# Block packages whose own tests or tools use Ledare's internal targets. Their
# tests stay in their blocks; moving them out only to drop a block from this
# list misplaces them (decisions/blocks.md, "Tests of Ledare that need real
# blocks are in framework_tests"). New blocks should not be added here: blocks
# outside it (such as //blocks/buck_stage, //blocks/current_mirror,
# //blocks/dac_comparator and //blocks/rc_lowpass) guard Ledare's public
# block-authoring surface directly. Ledare's internal package groups that
# blocks' tests draw through (the layout's draw/, drawers/ and rows/) name
# these too.
INTERNAL_BLOCKS = [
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
    "//blocks/resistor_preamp",
    "//blocks/strongarm",
    "//blocks/voltage_divider",
]

INTERNAL = [
    "//ledare/...",
] + INTERNAL_BLOCKS + [
    # The in-repo PDK packages use the internal PDK build rules until steps 2-4
    # move the tools into the public toolbox surface.
    "//pdks/...",
    # The public API tests in a subpackage must exercise external visibility.
    "//framework_tests/private/...",
    "//tools/format",
    "//scratch/...",
]
