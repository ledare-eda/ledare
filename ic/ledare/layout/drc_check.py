"""DRC of a block's layout: the main module of DRC's report action, and
what a sweep and tests run DRC with (`drc_report`).

    drc_check drc-report --gds=<path> --pdk=gf180mcuD --magic=<path>
                         --klayout=<path> --report=<path> --files=<path>

`drc-report` runs the decks that the PDK's descriptor names, Magic's,
KLayout's or both, and Magic's antenna check, with `--klayout`
//tools/klayout:strmrun, and writes its DrcReport, binary, whether or not
the layout passes, and KLayout's report of where each violation is into
`--files`; its test is ic/ledare/layout/reading.py's `drc`. A program of
its own, which loads DRC's report alone and none of the other checks'
code, so that a change to another check's report or code reruns no DRC
(decisions/verification.md, "A report is in a file that only its readers
load"). The action names its files by their paths, as Bazel's actions do.
"""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
from collections.abc import Mapping, Sequence
from pathlib import Path

from ic.ledare import arguments
from ic.ledare.layout import cell_pb2, drc_report_pb2, eda
from ic.ledare.pdk import pdk as pdk_lib


def _drc_rules(
    rules: Mapping[tuple[str, str], int],
) -> list[drc_report_pb2.DrcRule]:
    """A deck's rules, each by its name in the deck's report and its
    description, by description."""
    return [
        drc_report_pb2.DrcRule(name=name, description=description, violations=n)
        for (name, description), n in sorted(
            rules.items(), key=lambda item: (item[0][1], item[0][0])
        )
    ]


def _rect(rect: tuple[int, int, int, int]) -> cell_pb2.Rect:
    x0, y0, x1, y1 = rect
    return cell_pb2.Rect(x0=x0, y0=y0, x1=x1, y1=y1)


def _antenna(violation: eda.Antenna) -> drc_report_pb2.AntennaViolation:
    return drc_report_pb2.AntennaViolation(
        cell=violation.cell,
        plane=violation.plane,
        ratio=violation.ratio,
        limit=violation.limit,
        figure=violation.figure,
        gate=_rect(violation.gate),
        antenna=_rect(violation.antenna),
    )


def drc_report(
    pdk: pdk_lib.Pdk, gds: Path, workdir: Path, magic: Path, klayout: Path
) -> drc_report_pb2.DrcReport:
    """Runs the DRC decks the PDK's descriptor names on the top cell of
    `gds`, in `workdir`, Magic's antenna check among them. `klayout` is
    //tools/klayout:strmrun."""
    decks, result = eda.pdk_drc(pdk, gds, workdir, magic, klayout)
    return drc_report_pb2.DrcReport(
        cell=result.cell,
        pdk=pdk.name,
        deck="; ".join(deck.describe() for deck in decks),
        violations=result.violations,
        rules=_drc_rules(result.named),
        decks=[
            drc_report_pb2.DrcDeck(
                kind=deck.kind,
                deck=deck.deck,
                options=deck.options,
                violations=deck.result.violations,
                rules=_drc_rules(deck.result.named),
                antennas=[_antenna(a) for a in deck.result.antennas],
            )
            for deck in decks
        ],
    )


# What the DRC decks write in their directory, which their errors name.
_DRC_LOGS = ("magic.log", "klayout.log", "antenna/magic.log")

# Of the decks' files, what DRC's action keeps: KLayout's report of where
# each violation is, which eda.klayout_drc makes the same wherever it ran.
# The logs aren't, and print where a deck fails; nor are the antenna
# check's, its extraction's .ext files, its script with the GDS's path and
# its log, in `antenna`.
_DRC_FILES = ("drc.lyrdb",)


def report_drc(args: argparse.Namespace) -> bool:
    """DRC's action: runs the decks that the PDK's descriptor names, and
    writes its report, binary, and into `--files` KLayout's report of where
    each violation is, where a KLayout deck ran, whether or not the layout
    passes; fails, with the decks' logs, where a deck does (a ToolError),
    so that nothing reads a report of decks that didn't run."""
    pdk = pdk_lib.load(args.pdk)
    with tempfile.TemporaryDirectory() as workdir:
        try:
            # Not resolved: the wrappers find the tools in their runfiles,
            # next to them.
            report = drc_report(
                pdk,
                Path(args.gds).resolve(),
                Path(workdir),
                Path(args.magic).absolute(),
                Path(args.klayout).absolute(),
            )
        except eda.ToolError:
            # The decks' files are in a temporary directory, which errors
            # refer to.
            for log in _DRC_LOGS:
                if (Path(workdir) / log).exists():
                    sys.stderr.write((Path(workdir) / log).read_text())
            raise
        files = Path(args.files)
        files.mkdir(parents=True, exist_ok=True)
        for name in _DRC_FILES:
            if (Path(workdir) / name).exists():
                shutil.copyfile(Path(workdir) / name, files / name)
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    drc = commands.add_parser("drc-report")
    for flag in ("--gds", "--pdk", "--magic", "--klayout", "--report"):
        drc.add_argument(flag, required=True)
    # The directory into which it writes KLayout's report of where each
    # violation is.
    drc.add_argument("--files", required=True)
    args = arguments.parse(parser, argv)
    return 0 if report_drc(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
