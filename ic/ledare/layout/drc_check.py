"""Run the configured DRC package decks and adapt their report for Ledare."""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
from collections import defaultdict
from collections.abc import Sequence
from pathlib import Path

import gdstk

from ic.drc import decks_pb2, report_pb2, rules_pb2, runner
from ic.drc.resources import Resources, configuration
from ic.ledare import arguments
from ic.ledare.layout import cell_pb2, drc_report_pb2
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk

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


def adapt(report: report_pb2.Report) -> drc_report_pb2.DrcReport:
    """Keep Ledare's rule names, counts and antenna figures from package data."""
    decks: list[drc_report_pb2.DrcDeck] = []
    combined: dict[tuple[str, str], int] = defaultdict(int)
    descriptions: list[str] = []
    for found in report.decks:
        config = found.configuration
        # I5 gives guideline findings their own sign-off. Until then they
        # cannot enter Ledare's mandatory DRC report or its gate.
        if config.id == "guidelines":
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
    )


def drc_report(
    pdk: Pdk | str,
    gds: Path,
    workdir: Path,
) -> drc_report_pb2.DrcReport:
    """Run the package's rule decks; I5 will run guideline decks."""
    name = pdk if isinstance(pdk, str) else pdk.name
    tops = [cell.name for cell in gdstk.read_gds(str(gds)).top_level()]
    if len(tops) != 1:
        raise ValueError(f"{gds} must have one top cell, got {tops}")
    config = configuration(name)
    rule_decks = [deck for deck in config.decks if deck.id != "guidelines"]
    config.ClearField("decks")
    config.decks.extend(rule_decks)
    return adapt(runner.check(config, gds, tops[0], workdir, Resources.for_pdk(name)))


def report_drc(args: argparse.Namespace) -> bool:
    """Write Ledare's binary report and the native KLayout reports."""
    with tempfile.TemporaryDirectory() as directory:
        workdir = Path(directory)
        try:
            report = drc_report(args.pdk, Path(args.gds), workdir)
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
    args = arguments.parse(parser, argv)
    return 0 if report_drc(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
