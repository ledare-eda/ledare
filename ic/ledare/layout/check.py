"""Checks a block's layout: the main module of `ledare_block` layout tests.

    check drc --gds=<rlocation> --pdk=gf180mcuD --magic=<rlocation>
              --klayout=<rlocation>
    check lvs --report=<rlocation> --netgen_report=<rlocation>

`drc` runs the DRC decks the PDK's descriptor names: Magic's, KLayout's or
both (`--klayout` is //tools/klayout:strmrun). `lvs` reads the report of LVS, which
runs as a build action (ic/ledare/layout/lvs.py), so that the post-layout spec
test can read the same report. Each writes its report (a DrcReport or
LvsReport textproto) to Bazel's undeclared outputs, with Magic's DRC files or
netgen's LVS report, and fails if the layout doesn't pass.
"""

from __future__ import annotations

import argparse
import os
import shutil
import sys
import tempfile
from collections.abc import Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare.layout import eda, extracted, verification_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim import netlister


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def _outputs() -> Path:
    directory = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    return Path(directory) if directory else Path(tempfile.mkdtemp())


def _write(report: Message, path: Path) -> None:
    path.write_text(text_format.MessageToString(report))
    print(f"Report: {path}")


def drc_report(
    pdk: pdk_lib.Pdk, gds: Path, workdir: Path, magic: Path, klayout: Path
) -> verification_pb2.DrcReport:
    """Runs the DRC decks the PDK's descriptor names on the top cell of
    `gds`, in `workdir`. `klayout` is //tools/klayout:strmrun."""
    deck, result = eda.pdk_drc(pdk, gds, workdir, magic, klayout)
    return verification_pb2.DrcReport(
        cell=result.cell,
        pdk=pdk.name,
        deck=deck,
        violations=result.violations,
        rules=[
            verification_pb2.DrcRule(description=rule, violations=count)
            for rule, count in sorted(result.rules.items())
        ],
    )


def lvs_report(
    magic: Path, netgen: Path, pdk: pdk_lib.Pdk, gds: Path, spice: Path, workdir: Path
) -> verification_pb2.LvsReport:
    """Compares the top cell of `gds` with the subcircuit of the same name in
    `spice`, in `workdir`."""
    gds_sha256 = eda.gds_sha256(gds)
    cell, layout_netlist = eda.extract(magic, pdk, gds, workdir)
    result = eda.lvs(netgen, pdk, (layout_netlist, cell), (spice, cell), workdir)
    return verification_pb2.LvsReport(
        cell=cell,
        pdk=pdk.name,
        netlists_match=result.netlists_match,
        properties_match=result.properties_match,
        result=result.result,
        gds_sha256=gds_sha256,
    )


@dataclass(frozen=True)
class PostLayout:
    """A layout that passes LVS, extracted for post-layout simulation."""

    # The extracted netlist, as a block to simulate in place of the schematic.
    block: Block
    lvs: verification_pb2.LvsReport
    # The extracted netlist's file.
    netlist: Path


def extract_verified(
    magic: Path,
    netgen: Path,
    pdk: pdk_lib.Pdk,
    gds: Path,
    schematic: Block,
    workdir: Path,
) -> PostLayout:
    """Runs LVS of `gds` against `schematic` and extracts its parasitics, at
    the same time, in `workdir` (`schematic.spice`, `lvs/` and `pex/`).
    Raises extracted.UnverifiedError, with the LVS report, if it doesn't
    pass LVS."""
    workdir.mkdir(parents=True, exist_ok=True)
    spice = workdir / "schematic.spice"
    spice.write_text(netlister.subcircuits(schematic.package, pdk.descriptor))
    with ThreadPoolExecutor(max_workers=2) as pool:
        lvs = pool.submit(lvs_report, magic, netgen, pdk, gds, spice, workdir / "lvs")
        netlist = pool.submit(eda.extract_parasitics, magic, pdk, gds, workdir / "pex")
        report = lvs.result()
        # A layout that doesn't pass LVS is reported as that, even if
        # extracting its parasitics fails too.
        extracted.require_lvs(report)
        path = netlist.result()
    block = extracted.block(schematic, path.read_text(), report)
    return PostLayout(block=block, lvs=report, netlist=path)


def check_drc(args: argparse.Namespace, outputs: Path) -> bool:
    pdk = pdk_lib.load(args.pdk)
    report = drc_report(
        pdk,
        _runfile(args.gds),
        outputs / "drc",
        _runfile(args.magic),
        _runfile(args.klayout),
    )
    _write(report, outputs / "drc_report.textproto")
    print(f"DRC of {report.cell} on {pdk.name}: {report.violations} violation(s)")
    for rule in report.rules:
        print(f"  {rule.violations:6d}  {rule.description}")
    return report.violations == 0


def check_lvs(args: argparse.Namespace, outputs: Path) -> bool:
    report = verification_pb2.LvsReport.FromString(_runfile(args.report).read_bytes())
    _write(report, outputs / "lvs_report.textproto")
    shutil.copyfile(_runfile(args.netgen_report), outputs / "lvs.report")
    print(f"LVS of {report.cell} on {report.pdk}: {report.result}")
    if not report.properties_match:
        print("Device sizes differ")
    passed = report.netlists_match and report.properties_match
    if not passed:
        print("See netgen's report, lvs.report in the test's outputs")
    return passed


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    drc = commands.add_parser("drc")
    lvs = commands.add_parser("lvs")
    drc.add_argument("--gds", required=True)
    drc.add_argument("--pdk", required=True)
    drc.add_argument("--magic", required=True)
    drc.add_argument("--klayout", required=True)
    lvs.add_argument("--report", required=True)
    lvs.add_argument("--netgen_report", required=True)
    args = parser.parse_args(argv)
    outputs = _outputs()
    passed = (check_drc if args.command == "drc" else check_lvs)(args, outputs)
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
