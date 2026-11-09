"""Run the configured DRC package decks and adapt their report for Ledare."""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
from collections import defaultdict
from collections.abc import Sequence
from pathlib import Path
from typing import cast

from ic.drc import decks_pb2, report_pb2, rules_pb2, runner
from ic.drc.resources import Resources, configuration
from ic.ledare import arguments
from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import from_library
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.signoff.drc import drc_report_pb2

_KINDS = {
    "magic_drc": pdk_pb2.DeckRules.MAGIC_DRC,
    "klayout_drc": pdk_pb2.DeckRules.KLAYOUT_DRC,
    "magic_antenna": pdk_pb2.DeckRules.MAGIC_ANTENNA,
    "own": pdk_pb2.DeckRules.OWN,
}


def _rect(rect: report_pb2.Rect) -> cell_pb2.Rect:
    return cell_pb2.Rect(x0=rect.x0, y0=rect.y0, x1=rect.x1, y1=rect.y1)


def _antenna(antenna: report_pb2.Antenna) -> drc_report_pb2.AntennaViolation:
    return drc_report_pb2.AntennaViolation(
        cell=antenna.cell,
        plane=antenna.plane,
        ratio=antenna.ratio,
        limit=antenna.limit,
        figure=antenna.figure,
        gate=_rect(antenna.gate),
        antenna=_rect(antenna.antenna),
    )


def _rules(rules: Sequence[report_pb2.Rule]) -> list[drc_report_pb2.DrcRule]:
    return [
        drc_report_pb2.DrcRule(
            name=rule.name,
            description=rule.description,
            violations=len(rule.violations),
        )
        for rule in sorted(rules, key=lambda rule: (rule.description, rule.name))
        if rule.kind == rules_pb2.rule
    ]


def _origin(
    output: str,
    violation: report_pb2.Violation,
    cells: dict[str, list[cell_pb2.Shape]],
) -> cell_pb2.Shape.Source:
    """Read the recorded source of the conductor under a landing's marker,
    if known: of an output that the deck names `<guideline>_<cut>_<conductor>`,
    as "DMF.5_Via1_Metal1", a cut's landing on a conductor. Every such
    output has one, which the readers judge by of the guideline that the
    PDK's sign-off file names (`PackageGuidelines.end_pads`), as this
    program loads no sign-off file."""
    parts = output.split("_")
    if len(parts) < 3:
        return cell_pb2.Shape.UNKNOWN
    conductor = parts[-1]
    layer = "poly" if conductor == "Poly2" else "m" + conductor.removeprefix("Metal")
    if layer == "m" or not violation.places:
        return cell_pb2.Shape.UNKNOWN
    sources: set[int] = set()
    for place in violation.places:
        shapes = cells.get(place.cell)
        if shapes is None or not place.HasField("bounds_nm"):
            return cell_pb2.Shape.UNKNOWN
        box = place.bounds_nm
        cut = Rect(box.x0, box.y0, box.x1, box.y1)
        contributing = [
            (shape.source, Rect.of(shape.rect).grown(1))
            for shape in shapes
            if shape.layer == layer and Rect.of(shape.rect).grown(1).overlaps(cut)
        ]
        covered = [
            Rect(
                max(box.x0, cut.x0),
                max(box.y0, cut.y0),
                min(box.x1, cut.x1),
                min(box.y1, cut.y1),
            )
            for _, box in contributing
        ]
        # KLayout can round a marker edge outward by 1 nm. Several
        # recorded shapes may jointly cover one landing.
        if union_area(covered) != cut.area:
            return cell_pb2.Shape.UNKNOWN
        sources.update(source for source, _ in contributing)
    if cell_pb2.Shape.UNKNOWN in sources:
        return cell_pb2.Shape.UNKNOWN
    # A hand-drawn pad over generated metal is the block's intervention.
    if cell_pb2.Shape.BLOCK in sources:
        return cell_pb2.Shape.BLOCK
    return cell_pb2.Shape.GENERATED


def _identity(deck: decks_pb2.Deck) -> tuple[str, list[str]]:
    kind = deck.WhichOneof("runner")
    if kind == "magic_drc":
        return deck.magic_drc.style, []
    if kind == "magic_antenna":
        return "antennacheck", [f"style={deck.magic_antenna.style}"]
    if kind == "klayout_drc":
        config = deck.klayout_drc
        return Path(config.deck or config.package_deck).name, [
            f"{variable.name}={variable.value}" for variable in config.variables
        ]
    raise ValueError(f"unknown DRC runner for {deck.id}")


def adapt(
    report: report_pb2.Report, cells: cell_pb2.Library | None = None
) -> drc_report_pb2.DrcReport:
    """Keep mandatory rules and guideline outputs separate in Ledare."""
    decks: list[drc_report_pb2.DrcDeck] = []
    guidelines: list[report_pb2.Rule] = []
    origins: list[drc_report_pb2.GuidelineOrigin] = []
    by_cell = (
        {cell.name: list(cell.geometry.shapes) for cell in cells.cells} if cells else {}
    )
    if cells is not None:
        by_cell[cells.top] = [
            cell_pb2.Shape(
                layer=shape.layer,
                rect=shape.rect.proto(),
                net=shape.net,
                source=cast(cell_pb2.Shape.Source, shape.source),
            )
            for _, shape in from_library(cells).flat()
        ]
    combined: dict[tuple[str, str], int] = defaultdict(int)
    descriptions: list[str] = []
    for found in report.decks:
        config = found.configuration
        if config.id == "guidelines":
            for rule in found.rules:
                if rule.kind == rules_pb2.guideline:
                    guidelines.append(rule)
                    origins.extend(
                        drc_report_pb2.GuidelineOrigin(
                            source=_origin(rule.name, violation, by_cell)
                        )
                        for violation in rule.violations
                    )
            continue
        if config.id not in _KINDS:
            raise ValueError(f"unknown DRC deck id: {config.id}")
        name, options = _identity(config)
        kind = _KINDS[config.id]
        for rule in found.rules:
            if rule.kind == rules_pb2.rule and rule.violations:
                combined[(rule.name, rule.description)] += len(rule.violations)
        antennas = [
            _antenna(violation.antenna)
            for rule in found.rules
            for violation in rule.violations
            if violation.HasField("antenna")
        ]
        antennas.sort(
            key=lambda antenna: (
                -antenna.figure,
                antenna.cell,
                antenna.plane,
                antenna.gate.x0,
                antenna.gate.y0,
                antenna.antenna.x0,
                antenna.antenna.y0,
            )
        )
        decks.append(
            drc_report_pb2.DrcDeck(
                kind=kind,
                deck=name,
                options=options,
                violations=found.violations,
                rules=_rules(
                    [
                        rule
                        for rule in found.rules
                        if rule.kind == rules_pb2.rule
                        and (rule.violations or config.id == "own")
                    ]
                ),
                antennas=antennas,
            )
        )
        tool = "klayout" if config.WhichOneof("runner") == "klayout_drc" else "magic"
        shown = options if tool == "klayout" else []
        descriptions.append(" ".join([tool, name, *shown]))
    rules = [
        drc_report_pb2.DrcRule(name=name, description=description, violations=count)
        for (name, description), count in sorted(
            combined.items(), key=lambda item: (item[0][1], item[0][0])
        )
    ]
    return drc_report_pb2.DrcReport(
        cell=report.cell,
        pdk=report.pdk,
        deck="; ".join(descriptions),
        violations=report.violations,
        rules=rules,
        decks=decks,
        guidelines=guidelines,
        guideline_findings=report.guideline_findings,
        guideline_origins=origins,
    )


def drc_report(
    pdk: Pdk | str,
    gds: Path,
    workdir: Path,
    cells: Path | None = None,
) -> drc_report_pb2.DrcReport:
    """Run all configured decks, keeping guideline findings separate."""
    name = pdk if isinstance(pdk, str) else pdk.name
    tops = runner.top_cells(gds)
    if len(tops) != 1:
        raise ValueError(f"{gds} must have one top cell, got {tops}")
    found = runner.check(
        configuration(name), gds, tops[0], workdir, Resources.for_pdk(name)
    )
    library = cell_pb2.Library.FromString(cells.read_bytes()) if cells else None
    return adapt(found, library)


def report_drc(args: argparse.Namespace) -> bool:
    """Write Ledare's binary report and the native KLayout reports."""
    with tempfile.TemporaryDirectory() as directory:
        workdir = Path(directory)
        try:
            report = drc_report(
                args.pdk,
                Path(args.gds),
                workdir,
                Path(args.cells) if args.cells else None,
            )
        except (runner.ToolError, ValueError, OSError):
            for log in sorted(workdir.rglob("*.log")):
                sys.stderr.write(log.read_text())
            raise
        files = Path(args.files)
        files.mkdir(parents=True, exist_ok=True)
        for native in workdir.glob("*/drc.lyrdb"):
            name = (
                "drc.lyrdb"
                if native.parent.name == "klayout_drc"
                else (native.parent.name + ".lyrdb")
            )
            shutil.copyfile(native, files / name)
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    drc = commands.add_parser("drc-report")
    for flag in ("--gds", "--pdk", "--report", "--files"):
        drc.add_argument(flag, required=True)
    drc.add_argument("--cells")
    args = arguments.parse(parser, argv)
    return 0 if report_drc(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
