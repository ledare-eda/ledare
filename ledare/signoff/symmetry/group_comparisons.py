# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every member comparison of the matched groups' comparison, the crate's
(groups.rs), for the tests (proposals/done/layout_in_rust.md, step 16j): the
check's report keeps a rule's shortfalls alone, so that the comparisons
that pass are read of group_lines.rs's lines, of the readings and the
calibration that the report's program took, built in process of a test's
netlist, operating point and units, and asked as a sweep asks them
(symmetry_program.py's `symmetry_report`). Each rule's shortfalls are the
report's, which the lines must give too, and so are its other figures, so
that a test holds the check's own verdict.

`groups` stands where mirror.py's deleted `compare_groups` stood in the
tests: its `Group`, `Rule` and `Member` are what that module's
`GroupComparison`, `RuleComparison` and `MemberComparison` held."""

from __future__ import annotations

import math
import os
import struct
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.symmetry import mirror, symmetry_program, symmetry_report_pb2
from ledare.signoff.symmetry.symmetry_readings import Units
from ledare.spec.spec import Spec

# group_lines.rs, in the runfiles.
LINES = ledare_runfiles.own_path("ledare/signoff/symmetry/group_lines")


@dataclass(frozen=True)
class Member:
    """Two members of a matched group compared on a net that they share,
    or two of a passive group's electrical elements: each one's value, and
    the most by which the two may differ; "V" for the drops, "fF" for the
    coupling, "" for a passive's share of its voltage; and each side's
    members where either is an element of several, none where each side is
    one member."""

    net: str
    member: str
    value: float
    other: str
    other_value: float
    limit: float
    unit: str
    member_devices: tuple[str, ...] = ()
    other_devices: tuple[str, ...] = ()

    @property
    def difference(self) -> float:
        return abs(self.value - self.other_value)

    @property
    def short(self) -> bool:
        """Whether the values differ by more than the limit."""
        return self.difference > self.limit


@dataclass(frozen=True)
class Rule:
    """A parasitic rule of a group's level: every comparison of its
    members, those that fall short of it as the report gives them, or why
    it wasn't measured; how many comparisons it leaves to the pairs; the
    current per unit finger and two units' sigma of the drops, the units'
    spread of a group of passives and what it rests on."""

    rule: str
    comparisons: list[Member]
    shortfalls: list[Member]
    not_checked: str
    covered: int
    finger_current: float
    unit_sigma: float
    unit_spread: float
    resting: str
    passive: bool


@dataclass(frozen=True)
class Group:
    """A matched group of the top module, and the parasitic rules that its
    level asks for, or why they weren't measured."""

    group: str
    level: str
    rules: list[Rule]
    not_checked: str


def _unhexed(text: str) -> str:
    return "" if text == "-" else bytes.fromhex(text).decode()


def _figure(text: str) -> float:
    """A figure of group_lines.rs's line, `~` and its bits."""
    assert text.startswith("~"), text
    value: float = struct.unpack(">d", bytes.fromhex(text[1:]))[0]
    return value


def _counted(words: list[str]) -> tuple[tuple[str, ...], list[str]]:
    """The names that group_lines.rs's line counts first of `words`, and
    the words after them."""
    count = int(words[0])
    return tuple(_unhexed(w) for w in words[1 : 1 + count]), words[1 + count :]


def _parsed(lines: list[str]) -> list[Group]:
    """group_lines.rs's lines as groups."""
    groups: list[Group] = []
    for line in lines:
        words = line.split(" ")
        if words[0] == "ERR":
            raise RuntimeError(f"group_lines.rs: {words[1]}: {_unhexed(words[2])}")
        if words[0] == "G":
            groups.append(
                Group(_unhexed(words[1]), _unhexed(words[2]), [], _unhexed(words[3]))
            )
        elif words[0] == "R":
            groups[-1].rules.append(
                Rule(
                    rule=_unhexed(words[1]),
                    comparisons=[],
                    shortfalls=[],
                    not_checked=_unhexed(words[2]),
                    covered=int(words[3]),
                    finger_current=_figure(words[4]),
                    unit_sigma=_figure(words[5]),
                    unit_spread=_figure(words[6]),
                    resting=_unhexed(words[7]),
                    passive=words[8] == "true",
                )
            )
        else:
            assert words[0] == "MC", line
            member_devices, rest = _counted(words[8:])
            other_devices, rest = _counted(rest)
            assert not rest, line
            groups[-1].rules[-1].comparisons.append(
                Member(
                    net=_unhexed(words[1]),
                    member=_unhexed(words[2]),
                    value=_figure(words[5]),
                    other=_unhexed(words[3]),
                    other_value=_figure(words[6]),
                    limit=_figure(words[7]),
                    unit=_unhexed(words[4]),
                    member_devices=member_devices,
                    other_devices=other_devices,
                )
            )
    return groups


def _member(found: symmetry_report_pb2.MemberComparison) -> Member:
    return Member(
        found.net,
        found.member,
        found.value,
        found.other,
        found.other_value,
        found.limit,
        found.unit,
        tuple(found.member_devices),
        tuple(found.other_devices),
    )


def _same(a: float, b: float) -> bool:
    """The same figure, NaNs alike."""
    return a == b or (math.isnan(a) and math.isnan(b))


def _held(groups: list[Group], report: symmetry_report_pb2.SymmetryReport) -> None:
    """Each rule's shortfalls the report's, and the lines' figures the
    report's of the same groups and rules, in their order. Raises
    AssertionError where the two differ."""
    assert [g.group for g in groups] == [g.group for g in report.groups], (
        [g.group for g in groups],
        [g.group for g in report.groups],
    )
    for group, reported in zip(groups, report.groups, strict=True):
        assert (group.level, group.not_checked) == (
            reported.level,
            reported.not_checked,
        )
        assert [r.rule for r in group.rules] == [r.rule for r in reported.rules]
        for rule, given in zip(group.rules, reported.rules, strict=True):
            short = [c for c in rule.comparisons if c.short]
            rule.shortfalls.extend(_member(s) for s in given.shortfalls)
            assert short == rule.shortfalls, (group.group, rule.rule, short)
            assert (
                rule.not_checked,
                rule.covered,
                len(rule.comparisons),
                rule.resting,
                rule.passive,
            ) == (
                given.not_checked,
                given.covered,
                given.compared,
                given.resting,
                given.passive,
            ), (group.group, rule.rule)
            for mine, theirs in (
                (rule.finger_current, given.finger_current),
                (rule.unit_sigma, given.unit_sigma),
                (rule.unit_spread, given.unit_spread),
            ):
                assert _same(mine, theirs), (group.group, rule.rule, mine, theirs)


def _lines(
    pdk: pdk_lib.Pdk,
    schematic: circuit_pb2.Package,
    readings: bytes,
    asked: symmetry_program.Asked | None,
    extraction: bytes | Path | None = None,
    cells: bytes | Path | None = None,
) -> list[str]:
    """group_lines.rs's lines of `readings`, at the calibration that `asked`
    answers, where it gives one, their passives' sizes those of
    `extraction`, the extraction's typed result's bytes or its file, and of
    `cells`, the layout's cells' bytes or their file, where they are given
    (`--extraction`, `--cells`)."""
    files = runfiles.Create()
    program = files.Rlocation(LINES) if files is not None else None
    assert program is not None, "group_lines.rs is in the runfiles"
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        written = Path(directory) / "readings.binpb"
        written.write_bytes(readings)
        circuit = Path(directory) / "circuit.binpb"
        circuit.write_bytes(schematic.SerializeToString())
        descriptor = Path(directory) / "descriptor.binpb"
        descriptor.write_bytes(pdk.descriptor.SerializeToString())
        extra: list[str] = [f"--descriptor={descriptor}"]
        if extraction is not None:
            typed = Path(directory) / "extraction.binpb"
            typed.write_bytes(
                extraction.read_bytes() if isinstance(extraction, Path) else extraction
            )
            extra.append(f"--extraction={typed}")
        if cells is not None:
            drawn = Path(directory) / "cells.binpb"
            drawn.write_bytes(cells.read_bytes() if isinstance(cells, Path) else cells)
            extra.append(f"--cells={drawn}")
        if asked is not None:
            calibration = Path(directory) / "calibration.binpb"
            calibration.write_bytes(asked.SerializeToString())
            extra.append(f"--calibration={calibration}")
        done = subprocess.run(
            [
                program,
                str(written),
                str(circuit),
                *extra,
            ],
            capture_output=True,
            text=True,
            check=True,
        )
    return done.stdout.splitlines()


@dataclass(frozen=True)
class FlatMirror:
    """The crate's mirror images of the nets and devices of a circuit's top
    module's flat netlist, by their flat names, and the nets that have none
    (compare.rs's `flat_mirror`), which mirror.py's deleted `flat_mirror`
    gave in Python."""

    nets: dict[str, str]
    devices: dict[str, str]
    unmirrored: frozenset[str]


def flat_mirror(package: circuit_pb2.Package) -> FlatMirror:
    """The crate's flat mirror of `package`'s top module, its mirrored pairs
    pairs too, of group_lines.rs's `--flat-mirror` lines."""
    files = runfiles.Create()
    program = files.Rlocation(LINES) if files is not None else None
    assert program is not None, "group_lines.rs is in the runfiles"
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        circuit = Path(directory) / "circuit.binpb"
        circuit.write_bytes(package.SerializeToString())
        done = subprocess.run(
            [program, "--flat-mirror", str(circuit)],
            capture_output=True,
            text=True,
            check=True,
        )
    nets: dict[str, str] = {}
    devices: dict[str, str] = {}
    unmirrored: set[str] = set()
    for line in done.stdout.splitlines():
        words = line.split(" ")
        if words[0] == "ERR":
            raise RuntimeError(f"group_lines.rs: {words[1]}: {_unhexed(words[2])}")
        if words[0] == "N":
            nets[_unhexed(words[1])] = _unhexed(words[2])
        elif words[0] == "D":
            devices[_unhexed(words[1])] = _unhexed(words[2])
        else:
            assert words[0] == "U", line
            unmirrored.add(_unhexed(words[1]))
    return FlatMirror(nets, devices, frozenset(unmirrored))


def comparison_alone(
    pdk: pdk_lib.Pdk,
    extraction: extraction_pb2.Extraction,
    schematic: circuit_pb2.Package,
    cells: bytes | Path | None = None,
) -> list[Group]:
    """The crate's comparison of `schematic`'s matched groups alone, of
    `extraction`'s readings without a calibration, its passives' sizes its
    own, and of the layout's cells `cells`, where they are given, apart
    from the report's program, which compares the pairs first and refuses
    there what the pairs' walk refuses: what the groups' own walk refuses,
    raised, a RuntimeError that names its class and words."""
    readings = symmetry_program._readings(extraction, schematic, None, None)
    return _parsed(
        _lines(pdk, schematic, readings, None, extraction.SerializeToString(), cells)
    )


def groups(
    pdk: pdk_lib.Pdk,
    extraction_message: extraction_pb2.Extraction,
    schematic: circuit_pb2.Package,
    operating: mirror.OperatingPoint | None = None,
    *,
    spec_class: type[Spec] | None = None,
    units: Units | None = None,
    cells: bytes | Path | None = None,
) -> list[Group]:
    """The matched groups of `schematic`'s top module compared in
    `extraction_message`, the typed result of its layout's extraction on
    `pdk`, its passives' sizes its own, of the layout's cells `cells`, where
    they are given, as symmetry_program.py's
    `symmetry_report` compares them, at `operating` and with `units`, which
    the program asks its calibration of, of a block of the spec
    `spec_class`, None for one without a spec: every comparison of each
    rule, of group_lines.rs's lines, each rule's shortfalls the report's."""
    readings = symmetry_program._readings(
        extraction_message, schematic, operating, spec_class
    )
    extraction = extraction_message.SerializeToString()
    asked: symmetry_program.Asked | None = None
    if operating is None and units is None:
        report = symmetry_program.report_of(pdk, schematic, readings, extraction, cells)
    else:
        report, asked = symmetry_program._asked(
            pdk, schematic, readings, operating, units, extraction, cells
        )
    found = _parsed(_lines(pdk, schematic, readings, asked, extraction, cells))
    _held(found, report)
    return found


def groups_of(
    pdk: pdk_lib.Pdk,
    schematic: circuit_pb2.Package | Path,
    readings: bytes | Path,
    extraction: bytes | Path | None = None,
    cells: bytes | Path | None = None,
) -> list[Group]:
    """The matched groups of `schematic`'s top module, the layout's circuit
    or its file, compared at the calibration of `readings`, a readings
    file's bytes or the file that a build wrote, with its passives' sizes
    `extraction`'s, the extraction's typed result's bytes or its file, and of
    `cells`, the layout's cells' bytes or their file, where they are given,
    as the report's action compares them: every
    comparison of each rule, of group_lines.rs's lines, each rule's
    shortfalls the report's (`report_of`)."""
    package = (
        circuit_pb2.Package.FromString(schematic.read_bytes())
        if isinstance(schematic, Path)
        else schematic
    )
    read = readings.read_bytes() if isinstance(readings, Path) else readings
    report = symmetry_program.report_of(pdk, package, read, extraction, cells)
    found = _parsed(_lines(pdk, package, read, None, extraction, cells))
    _held(found, report)
    return found
