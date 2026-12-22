# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The fourteen paired simulation selections in rc_reduction.md."""

load(":replay.bzl", "sizing_test")

visibility(["//scratch/..."])

_AC = ["frequency_response", "operating_point"]
_BOTH = ["gf180mcuD", "sky130A"]

def _case(block, tests, pdks = _BOTH, observe = False):
    return struct(
        block = "//blocks/" + block,
        tests = ["test_" + t for t in tests + ["area"]],
        pdks = pdks,
        observations = observe,
    )

def analysis_panel(name, aggressive = False):
    """Make paired tests and also allow building individual candidate reports.

    Args:
      name: Prefix of all targets.
      aggressive: Use the more approximate model in each candidate.
    """
    loop = _AC + ["offset", "slewing", "common_mode_loop_gain"]
    for row in [
        _case("buck_stage", ["high_side_drop", "low_side_drop", "switching"]),
        _case("current_dac", ["transfer", "transfer_into_receiver", "matching", "gradient", "code_transition"], ["sky130A"]),
        _case("fd_ota", loop, observe = True),
        _case("fd_ota:fd_ota_top_to_bottom", loop, observe = True),
        _case("folded_cascode:folded_cascode_library", _AC + ["output_swing", "offset", "settling", "gradient"], ["gf180mcuD"]),
        _case("miller_ota", _AC + ["slewing", "offset"]),
        _case("mirror_bank", ["coupling", "ratios", "output_step", "output_range", "matching", "drift", "gradient"], ["sky130A"]),
        _case("ota:ota_low_offset", _AC + ["offset", "gradient"], ["sky130A"]),
        _case("power_switch", ["drop", "off_current", "gate_energy"]),
    ]:
        stem = row.block.split(":")[-1].split("/")[-1].removesuffix("_library")
        for pdk in row.pdks:
            sizing_test(
                name = name + "_" + stem + "_" + pdk[0],
                block = row.block,
                pdk = pdk,
                parameters = {},
                tests = row.tests,
                observations = row.observations,
                aggressive = aggressive,
            )
