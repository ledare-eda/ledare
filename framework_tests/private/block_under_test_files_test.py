# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Verifies real blocks' `<name>_block_under_test_files` outputs.

Decodes every `BlockUnderTest` binary file built by
`//blocks/inverter:inverter_block_under_test_files` and
`//blocks/buffer:buffer_block_under_test_files` and checks that each schematic
and post-layout file carries the block's expected netlist kind, module body,
LVS report, and post-layout annotations.
"""

from __future__ import annotations

import sys
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.spec import spec_report_pb2
from ledare.spec.dut import dut_pb2

_EXPECTED_CASES: dict[tuple[str, str, str], tuple[str, int]] = {
    ("blocks/inverter", "inverter_gf180mcuD_simulations", "gf180mcuD"): (
        "//blocks/inverter:inverter",
        spec_report_pb2.SpecReport.SCHEMATIC,
    ),
    ("blocks/inverter", "inverter_sky130A_simulations", "sky130A"): (
        "//blocks/inverter:inverter",
        spec_report_pb2.SpecReport.SCHEMATIC,
    ),
    ("blocks/inverter", "inverter_gf180mcuD_postlayout_simulations", "gf180mcuD"): (
        "//blocks/inverter:inverter",
        spec_report_pb2.SpecReport.EXTRACTED,
    ),
    ("blocks/inverter", "inverter_sky130A_postlayout_simulations", "sky130A"): (
        "//blocks/inverter:inverter",
        spec_report_pb2.SpecReport.EXTRACTED,
    ),
    ("blocks/buffer", "buffer_gf180mcuD_simulations", "gf180mcuD"): (
        "//blocks/buffer:buffer",
        spec_report_pb2.SpecReport.SCHEMATIC,
    ),
    ("blocks/buffer", "buffer_sky130A_simulations", "sky130A"): (
        "//blocks/buffer:buffer",
        spec_report_pb2.SpecReport.SCHEMATIC,
    ),
    ("blocks/buffer", "buffer_gf180mcuD_postlayout_simulations", "gf180mcuD"): (
        "//blocks/buffer:buffer",
        spec_report_pb2.SpecReport.EXTRACTED,
    ),
    ("blocks/buffer", "buffer_sky130A_postlayout_simulations", "sky130A"): (
        "//blocks/buffer:buffer",
        spec_report_pb2.SpecReport.EXTRACTED,
    ),
}


def _find_top_module(package: circuit_pb2.Package) -> circuit_pb2.Module:
    for module in package.modules:
        if module.name == package.top:
            return module
    raise AssertionError(f"top module {package.top!r} missing from package")


def _check_file(path: Path, rlocation: str) -> tuple[str, str, str]:
    parts = Path(rlocation).parts
    if len(parts) < 4 or parts[-1] != "block_under_test.binpb":
        raise AssertionError(f"unexpected BlockUnderTest path: {rlocation}")
    package_dir = "/".join(parts[1:-2])
    pool_name = parts[-2]

    dut = dut_pb2.BlockUnderTest()
    dut.ParseFromString(path.read_bytes())

    key = (package_dir, pool_name, dut.report.pdk)
    if key not in _EXPECTED_CASES:
        raise AssertionError(f"unexpected case {key} from {rlocation}")
    expected_block, expected_netlist = _EXPECTED_CASES[key]

    assert dut.report.block == expected_block, (
        f"{rlocation}: report.block={dut.report.block!r}, want {expected_block!r}"
    )
    assert dut.report.netlist == expected_netlist, (
        f"{rlocation}: report.netlist={dut.report.netlist}, want {expected_netlist}"
    )
    assert dut.schematic.top, f"{rlocation}: missing source schematic top"
    assert dut.dut.testbench.top, f"{rlocation}: missing dut testbench top"

    top_module = _find_top_module(dut.dut.testbench)
    assert top_module.kind == circuit_pb2.Module.MANUFACTURABLE, (
        f"{rlocation}: top module {top_module.name!r} is not MANUFACTURABLE"
    )
    assert dut.report.module == top_module.name, (
        f"{rlocation}: report.module={dut.report.module!r} != top={top_module.name!r}"
    )

    if expected_netlist == spec_report_pb2.SpecReport.SCHEMATIC:
        assert top_module.WhichOneof("body") == "netlist", (
            f"{rlocation}: schematic top module has body {top_module.WhichOneof('body')!r}"
        )
        assert top_module.name == dut.schematic.top, (
            f"{rlocation}: schematic top {top_module.name!r} != source {dut.schematic.top!r}"
        )
        assert not dut.report.HasField("lvs"), (
            f"{rlocation}: schematic BlockUnderTest must not carry an LVS report"
        )
        assert not dut.dut.annotated, (
            f"{rlocation}: schematic BlockUnderTest must not carry post-layout annotations"
        )
    else:
        assert top_module.WhichOneof("body") == "cards", (
            f"{rlocation}: extracted top module has body {top_module.WhichOneof('body')!r}"
        )
        assert top_module.name == f"{dut.schematic.top}_extracted", (
            f"{rlocation}: extracted top {top_module.name!r} != {dut.schematic.top + '_extracted'!r}"
        )
        assert dut.report.HasField("lvs"), (
            f"{rlocation}: extracted BlockUnderTest missing LVS report"
        )
        assert dut.report.lvs.netlists_match, (
            f"{rlocation}: extracted LVS netlists_match is False"
        )
        assert dut.report.lvs.properties_match, (
            f"{rlocation}: extracted LVS properties_match is False"
        )
        assert dut.report.lvs.gds_sha256, (
            f"{rlocation}: extracted LVS report missing gds_sha256"
        )
        annotated = {entry.module: entry for entry in dut.dut.annotated}
        assert top_module.name in annotated, (
            f"{rlocation}: extracted module {top_module.name!r} missing from dut.annotated"
        )
        entry = annotated[top_module.name]
        assert entry.HasField("places") and len(entry.places.places) > 0, (
            f"{rlocation}: extracted module {top_module.name!r} missing finger places"
        )
        assert entry.HasField("units") and len(entry.units.units) > 0, (
            f"{rlocation}: extracted module {top_module.name!r} missing mismatch units"
        )
        assert (
            entry.HasField("schematic") and entry.schematic.top == dut.schematic.top
        ), f"{rlocation}: extracted module {top_module.name!r} missing source schematic"

    return key


def main(argv: list[str]) -> int:
    if not argv:
        print("usage: block_under_test_files_test <rlocation>...", file=sys.stderr)
        return 2
    files = runfiles.Create()
    assert files is not None
    seen: set[tuple[str, str, str]] = set()
    for rlocation in argv:
        resolved = files.Rlocation(rlocation)
        if resolved is None:
            print(f"runfile not found: {rlocation}", file=sys.stderr)
            return 1
        key = _check_file(Path(resolved), rlocation)
        assert key not in seen, f"duplicate case {key}"
        seen.add(key)

    assert seen == set(_EXPECTED_CASES), (
        f"covered cases {sorted(seen)} != expected {sorted(_EXPECTED_CASES)}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
