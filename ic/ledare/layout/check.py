"""Checks a block's layout: the main module of `ledare_block` layout tests.

    check drc --gds=<rlocation> --pdk=gf180mcuD --magic=<rlocation>
              --klayout=<rlocation>
    check lvs --gds=<rlocation> --spice=<rlocation> --pdk=gf180mcuD
              --magic=<rlocation> --netgen=<rlocation>

`drc` runs the DRC deck the PDK's descriptor names: Magic's or KLayout's
(`--klayout` is //tools/klayout:strmrun). `lvs` extracts the layout with Magic
and compares it in netgen with the schematic's netlist, whose subcircuit of the
same name as the layout's top cell is the reference. Each writes its report
(a DrcReport or LvsReport textproto) and the tools' logs to Bazel's undeclared
outputs, and fails if the layout doesn't pass.
"""

from __future__ import annotations

import argparse
import os
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare.layout import eda, verification_pb2
from ic.ledare.pdk import pdk as pdk_lib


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
    """Runs the DRC deck the PDK's descriptor names on the top cell of `gds`,
    in `workdir`. `klayout` is //tools/klayout:strmrun."""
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
    cell, extracted = eda.extract(magic, pdk, gds, workdir)
    result = eda.lvs(netgen, pdk, (extracted, cell), (spice, cell), workdir)
    return verification_pb2.LvsReport(
        cell=cell,
        pdk=pdk.name,
        netlists_match=result.netlists_match,
        properties_match=result.properties_match,
        result=result.result,
    )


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
    pdk = pdk_lib.load(args.pdk)
    report = lvs_report(
        _runfile(args.magic),
        _runfile(args.netgen),
        pdk,
        _runfile(args.gds),
        _runfile(args.spice),
        outputs / "lvs",
    )
    _write(report, outputs / "lvs_report.textproto")
    print(f"LVS of {report.cell} on {pdk.name}: {report.result}")
    if not report.properties_match:
        print("Device sizes differ; see lvs/lvs.report")
    return report.netlists_match and report.properties_match


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    drc = commands.add_parser("drc")
    lvs = commands.add_parser("lvs")
    for command in (drc, lvs):
        command.add_argument("--gds", required=True)
        command.add_argument("--pdk", required=True)
        command.add_argument("--magic", required=True)
    drc.add_argument("--klayout", required=True)
    lvs.add_argument("--spice", required=True)
    lvs.add_argument("--netgen", required=True)
    args = parser.parse_args(argv)
    outputs = _outputs()
    passed = (check_drc if args.command == "drc" else check_lvs)(args, outputs)
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
