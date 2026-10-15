"""Checks a block's layout: the main module of `ledare_block` layout tests.

    check drc --gds=<rlocation> --pdk=gf180mcuD --magic=<rlocation>
              --klayout=<rlocation>
    check lvs --report=<rlocation> --netgen_report=<rlocation>
    check symmetry --extracted=<rlocation> --circuit=<rlocation>
                   --pdk=gf180mcuD

`drc` runs the DRC decks the PDK's descriptor names: Magic's, KLayout's or
both (`--klayout` is //tools/klayout:strmrun). `lvs` reads the report of LVS, which
runs as a build action (ic/ledare/layout/lvs.py), so that the post-layout spec
test can read the same report. `symmetry` compares the parasitics of the
extracted netlist's nets with those of their mirror images, by the
schematic's symmetric and matched pairs (`--circuit`, a binary Package; see
mirror.py).
Each writes its report (a DrcReport, LvsReport or SymmetryReport textproto) to
Bazel's undeclared outputs, with Magic's DRC files or netgen's LVS report,
and fails if the layout doesn't pass.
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

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import eda, extracted, mirror, verification_pb2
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
        netlist = pool.submit(
            eda.extract_parasitics,
            magic,
            pdk,
            gds,
            workdir / "pex",
            schematic.package,
        )
        report = lvs.result()
        # A layout that doesn't pass LVS is reported as that, even if
        # extracting its parasitics fails too.
        extracted.require_lvs(report)
        path = netlist.result()
    block = extracted.block(schematic, path.read_text(), report)
    return PostLayout(block=block, lvs=report, netlist=path)


def symmetry_report(
    pdk: pdk_lib.Pdk, spice: str, schematic: circuit_pb2.Package
) -> verification_pb2.SymmetryReport:
    """Compares the parasitics of the nets of the extracted netlist of
    `schematic`'s top module with those of their mirror images."""
    report = verification_pb2.SymmetryReport(
        cell=schematic.top, pdk=pdk.name, symmetric=mirror.symmetric(schematic)
    )
    if report.symmetric:
        comparison = mirror.compare(spice, schematic, eda.extracted_cells(pdk))
        report.compared = comparison.compared
        report.unmirrored.extend(comparison.unmirrored)
        for mismatch in comparison.mismatches:
            report.mismatches.add(
                quantity=mismatch.quantity,
                mirror=mismatch.mirror,
                value=mismatch.value,
                mirror_value=mismatch.mirror_value,
                unit=mismatch.unit,
            )
    return report


def symmetry_summary(report: verification_pb2.SymmetryReport) -> str:
    """What `report` says, for people: how many parasitics differ from
    their mirror images', which, and the nets that weren't compared."""
    if not report.symmetric:
        return f"{report.cell} has no symmetric or matched pairs, so nothing to compare"
    lines = [
        f"Symmetry of {report.cell} on {report.pdk}: {len(report.mismatches)} of "
        f"{report.compared} parasitics differ from their mirror images'"
    ]
    if report.unmirrored:
        lines.append(
            "Not compared as mirror images by the matched pairs, which give them "
            "none: " + ", ".join(report.unmirrored)
        )
    lines += [
        f"  {m.quantity}: {m.value:.4g} {m.unit}, but {m.mirror}: "
        f"{m.mirror_value:.4g} {m.unit}"
        for m in report.mismatches
    ]
    return "\n".join(lines)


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


def check_symmetry(args: argparse.Namespace, outputs: Path) -> bool:
    pdk = pdk_lib.load(args.pdk)
    spice = _runfile(args.extracted).read_text()
    problem = eda.naming_error(spice)
    if problem is not None:
        # Without the schematic's names, there are no mirror images to find.
        print(
            f"The extracted netlist doesn't name its nets as the schematic does: {problem}"
        )
        return False
    report = symmetry_report(
        pdk,
        spice,
        circuit_pb2.Package.FromString(_runfile(args.circuit).read_bytes()),
    )
    _write(report, outputs / "symmetry_report.textproto")
    print(symmetry_summary(report))
    return not report.mismatches


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    drc = commands.add_parser("drc")
    lvs = commands.add_parser("lvs")
    symmetry = commands.add_parser("symmetry")
    drc.add_argument("--gds", required=True)
    drc.add_argument("--pdk", required=True)
    drc.add_argument("--magic", required=True)
    drc.add_argument("--klayout", required=True)
    lvs.add_argument("--report", required=True)
    lvs.add_argument("--netgen_report", required=True)
    symmetry.add_argument("--pdk", required=True)
    symmetry.add_argument("--extracted", required=True)
    symmetry.add_argument("--circuit", required=True)
    args = parser.parse_args(argv)
    outputs = _outputs()
    check = {"drc": check_drc, "lvs": check_lvs, "symmetry": check_symmetry}
    return 0 if check[args.command](args, outputs) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
