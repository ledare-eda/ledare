"""Every member comparison of the matched groups' comparison, the crate's
(groups.rs), for the tests (proposals/layout_in_rust.md, step 16j): the
check's report keeps a rule's shortfalls alone, so that the comparisons
that pass are read of gate.rs's lines, of the readings and the
calibration that the report's program took, built in process of a test's
netlist, operating point and units, and asked as a sweep asks them
(symmetry_program.py's `symmetry_report`). Each rule's shortfalls are the
report's, which the lines must give too, and so are its other figures, so
that a test holds the check's own verdict.

`groups` stands where mirror.py's `compare_groups` stood in the tests: its
`Group`, `Rule` and `Member` are what mirror.py's `GroupComparison`,
`RuleComparison` and `MemberComparison` held of it, which the crate
compares as it did (16h-3b)."""

from __future__ import annotations

import math
import os
import struct
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import eda
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.symmetry import mirror, symmetry_program, symmetry_report_pb2
from ledare.signoff.symmetry.symmetry_readings import Units
from ledare.spec.spec import Spec

# gate.rs, in the runfiles.
LINES = "_main/ledare/signoff/symmetry/gate_rust"


@dataclass(frozen=True)
class Member:
    """Two members of a matched group compared on a net that they share:
    each one's value, and the most by which the two may differ; "V" for
    the drops, "fF" for the coupling, "" for a passive's share of its
    voltage."""

    net: str
    member: str
    value: float
    other: str
    other_value: float
    limit: float
    unit: str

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
    """A figure of gate.rs's line, `~` and its bits."""
    assert text.startswith("~"), text
    value: float = struct.unpack(">d", bytes.fromhex(text[1:]))[0]
    return value


def _parsed(lines: list[str]) -> list[Group]:
    """gate.rs's lines, past its `SYMMETRIC` line, as groups."""
    groups: list[Group] = []
    for line in lines[1:]:
        words = line.split(" ")
        if words[0] == "ERR":
            raise RuntimeError(f"gate.rs: {words[1]}: {_unhexed(words[2])}")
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
            groups[-1].rules[-1].comparisons.append(
                Member(
                    net=_unhexed(words[1]),
                    member=_unhexed(words[2]),
                    value=_figure(words[5]),
                    other=_unhexed(words[3]),
                    other_value=_figure(words[6]),
                    limit=_figure(words[7]),
                    unit=_unhexed(words[4]),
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
) -> list[str]:
    """gate.rs's lines of `readings`, at the calibration that `asked`
    answers, where it gives one."""
    files = runfiles.Create()
    program = files.Rlocation(LINES) if files is not None else None
    assert program is not None, "gate.rs is in the runfiles"
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        written = Path(directory) / "readings.binpb"
        written.write_bytes(readings)
        circuit = Path(directory) / "circuit.binpb"
        circuit.write_bytes(schematic.SerializeToString())
        extra: list[str] = []
        if asked is not None:
            calibration = Path(directory) / "calibration.binpb"
            calibration.write_bytes(asked.SerializeToString())
            extra = [f"--calibration={calibration}"]
        done = subprocess.run(
            [
                program,
                str(written),
                str(circuit),
                *(f"{k}={v}" for k, v in eda.extracted_cells(pdk).items()),
                *extra,
            ],
            capture_output=True,
            text=True,
            check=True,
        )
    return done.stdout.splitlines()


def comparison_alone(
    pdk: pdk_lib.Pdk, spice: str, schematic: circuit_pb2.Package
) -> list[Group]:
    """The crate's comparison of `schematic`'s matched groups alone, of
    `spice`'s readings without a calibration, apart from the report's
    program, which compares the pairs first and refuses there what the
    pairs' walk refuses: what the groups' own walk refuses, raised, a
    RuntimeError that names its class and words."""
    readings = symmetry_program._readings(pdk, spice, schematic, None, None)
    return _parsed(_lines(pdk, schematic, readings, None))


def groups(
    pdk: pdk_lib.Pdk,
    spice: str,
    schematic: circuit_pb2.Package,
    operating: mirror.OperatingPoint | None = None,
    *,
    spec_class: type[Spec] | None = None,
    units: Units | None = None,
) -> list[Group]:
    """The matched groups of `schematic`'s top module compared in `spice`,
    its extracted netlist on `pdk`, as symmetry_program.py's
    `symmetry_report` compares them, at `operating` and with `units`, which
    the program asks its calibration of, of a block of the spec
    `spec_class`, None for one without a spec: every comparison of each
    rule, of gate.rs's lines, each rule's shortfalls the report's."""
    readings = symmetry_program._readings(pdk, spice, schematic, operating, spec_class)
    asked: symmetry_program.Asked | None = None
    if operating is None and units is None:
        report = symmetry_program.report_of(pdk, schematic, readings)
    else:
        report, asked = symmetry_program._asked(
            pdk, schematic, readings, operating, units
        )
    found = _parsed(_lines(pdk, schematic, readings, asked))
    _held(found, report)
    return found
