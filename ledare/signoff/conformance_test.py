# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Whether a PDK's answers to what sign-off checks catch what they claim to
(docs/proposals/done/signoff.md, "Conformance").

A descriptor answers each hazard of its catalogue (`Signoff` in
ledare/pdk/signoff.proto) by one of its decks and the rules of it that
report the hazard, by the figures that Ledare's check reads, or as
unchecked. A deck's answer is a claim, which nothing else checks: that the
rules it names catch the hazard. So each hazard that has a fixture
(hazard_fixtures.py), a layout that breaks it drawn from the PDK's rules, is
checked on the PDK as its descriptor answers it, with the decks that the
layout tests run:
- by a deck: every rule that the answer names must be one that the deck
  checks, where its report lists them (a KLayout deck's every category);
  the deck must report one of them, or, a deck of the hazard alone, any
  violation, as the DRC test lists them under the hazard's key
  (`attributed`); and the fixture must break no other rule, so that it is
  the hazard that the rule caught;
- by Ledare's check: the sign-off report must have a finding of the hazard
  that falls short; and so where Ledare estimates what the PDK leaves out,
  as sky130A's well bias, tap contacts, |V_GB| and matched sizes,
  gf180mcuD's forward bias, poly resistors' voltage and contact coverage,
  both PDKs' MOS capacitors' gate area and sky130A's speed-critical
  fanout, a hazard or a figure that an estimate answers being Ledare's check's on that PDK, its fixture
  falling short against the estimate, as the checks' programs fill the
  catalogue from it (ledare/pdk/check_estimates.py);
- as unchecked: the sign-off report must list it as unchecked, with the
  descriptor's reason.

So a PDK update that renames or drops any rule that an answer names, or a
deck option that drops it (as `-density` drops the density rules), fails
here, as does a new PDK's answer that its decks don't back. What it
doesn't show is that each named rule catches its part of the hazard: the
fixture breaks one of them (the antenna's, `m1`'s). A hazard that a deck
answers needs a fixture, as nothing else checks the claim.

The sign-off report of a fixture (`_report`) is the one that the sign-off
checks' action writes, which the build writes of the suite's fixtures
(conformance_fixtures.py, step 15j of proposals/done/layout_in_rust.md), and
DRC's report of one whose hazard a deck answers is of its layout drawn here
(`_drc`): the findings of Ledare's checks, the tap distance's since step 5a,
the well bias's since 8a, the tap contacts' and the contact coverage's since
8b-1, the redundant cuts' since 8b-2, the matched cuts' since 8c, the device
sizes' since G27 of proposals/done/pdk_rules.md, the MOS capacitors' since
its G19, the speed-critical fanout's since its G12 and the routing over
resistors' since its G4, and the unchecked hazards from the PDK's answers
alone, so that the unchecked branch holds by construction. A step that
builds a check of Ledare's adds it to that action, and its hazard's fixture
to hazard_fixtures.py and conformance_fixtures.py. The voltage check, which
reads no layout, holds its own fixture's devices and DC states, each beyond
a figure that it holds, the descriptor's or Ledare's estimate's, which it
must find every one of (`test_the_voltage_check_finds_its_fixture`), and so
does the resistor current check, which reads no layout either, and its
guideline's, the current that the PDK prefers, whose fixture exceeds that
figure and not the one that the resistor current check holds
(`test_the_preferred_resistor_current_check_finds_its_fixture`), each the
report that its program writes of the suite's fixture, which the build
writes too (`_resistor_currents`, conformance_fixtures.py, step 16j); the
high-voltage wells' check, which reads the drawn marker, its drawn well
without it, on a net above the rule's voltage
(`test_the_high_voltage_wells_check_finds_its_fixture`), the report that its
program writes of the suite's fixture, as the resistor currents'.

A PDK's package declares the suite (`hazard_conformance_test`,
ledare/signoff/conformance.bzl) for the checks that its list names: given
its list (`--list`), the suite holds each fixture of a check that the list
has an entry of, whichever its kind, and skips the others, so that a PDK
that lists fewer checks is held to those alone.

Run for each PDK: conformance_test.py <pdk> --list=<rlocation>.
"""

from __future__ import annotations

import math
import os
import re
import sys
import tempfile
import unittest
from collections import Counter
from collections.abc import Collection, Iterator, Sequence
from pathlib import Path
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ledare import exceptions_pb2
from ledare.layout import gds
from ledare.layout.tech import Tech
from ledare.pdk import (
    check_estimates,
    estimate_part_pb2,
    estimates_pb2,
    list_pb2,
    pdk_pb2,
    signoff_pb2,
)
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.signoff import (
    fixtures,
    hazard_fixtures,
    pool_readings,
    programs,
    report_pb2,
    reports_pb2,
)
from ledare.signoff.drc import klayout_report
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.inverters import inverter_spec
from ledare.signoff.electromigration.limits import limits_of
from ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2
from ledare.signoff.matching import matching_program
from ledare.signoff.poly_currents import poly_currents_report_pb2
from ledare.signoff.reading_tests import processes, shortfalls_pb2
from ledare.signoff.resistor_currents import resistor_currents_report_pb2
from ledare.signoff.voltages import voltages_report_pb2
from ledare.spec.conditions import Condition
from ledare.toolbox.drc import drc_check
from ledare.toolbox.signoff.electromigration.check import measure_target
from ledare.toolbox.signoff.poly_currents import poly_currents

PDK = ""

# The keys of the PDK's list's entries (`--list`), of which the suite holds
# those that a fixture breaks.
LISTED: frozenset[str] = frozenset()


def _listed_keys(rlocation: str) -> frozenset[str]:
    """The keys of the entries of the PDK's list at `rlocation`."""
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    listed = list_pb2.PdkList.FromString(Path(located).read_bytes())
    return frozenset(entry.key for entry in listed.checks)


def _directory() -> Path:
    """A new directory of the test's, for a program's files."""
    return Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))


# The DRC test's words of a violating rule that the target doesn't list:
# its item, its count, its deck, the key that lists it and the PDK
# (answers_reading.rs's `drc_problems`).
_UNLISTED = re.compile(
    r"(?P<item>.+?) fails, (?P<count>\d+) violation\(s\) of (?P<deck>.+), which "
    r"known_violations doesn't list for (?P<key>\w+) on (?P<pdk>\S+)"
)


def _item(rule: reports_pb2.DrcRule) -> str:
    """A rule as the DRC test names it, by its name in its deck's report, or
    Magic's description where it has none (answers_reading.rs's
    `drc_item`)."""
    return rule.name or rule.description


def _deck(deck: reports_pb2.DrcDeck) -> str:
    """A deck that ran, as the DRC test words it: its kind's name and its
    file or style (answers_reading.rs's `deck_words`)."""
    return f"{pdk_pb2.DeckRules.Deck.Name(deck.kind).lower()} {deck.deck}"


def attributed(drc: reports_pb2.DrcReport, files: Path) -> list[tuple[str, str, str]]:
    """Each rule that `drc`, DRC's report of the files `files`, found
    violating, by its deck and its item, with the key that the DRC test
    lists it under: the hazard whose answer, the PDK's, claims it, or
    `drc`. The answers program's DRC test (`answers_reading drc`) run on the
    report as a block's DRC test runs it (processes.py), of a target that
    lists nothing, so that each violating rule fails it under its key. Each
    violating rule of the report is held to be attributed once, by its deck,
    its item and its count, and the test's status to its problems."""
    directory = _directory()
    given = directory / "drc_report.binpb"
    given.write_bytes(drc.SerializeToString())
    outputs = directory / "outputs"
    outputs.mkdir()
    # The PDK's DRC judge configuration, which says which rules report which
    # hazard; none of a report of no PDK's.
    judge_arg = (
        f"--config={signoff_lib.judge_path(pdk_testing.load(drc.pdk))}"
        if drc.pdk
        else "--config="
    )
    status, printed = processes.run(
        processes.ANSWERS,
        [
            "drc",
            f"--report={given}",
            judge_arg,
            f"--files={files}",
        ],
        outputs,
    )
    _, _, failing = printed.partition("\nThe DRC check fails:\n")
    problems = [line.removeprefix("  ") for line in failing.splitlines()]
    found: list[tuple[str, str, str, int]] = []
    for problem in problems:
        unlisted = _UNLISTED.fullmatch(problem)
        if unlisted is not None:
            found.append(
                (
                    unlisted["deck"],
                    unlisted["item"],
                    unlisted["key"],
                    int(unlisted["count"]),
                )
            )
    violating = Counter(
        (_deck(deck), _item(rule), rule.violations)
        for deck in drc.decks
        for rule in deck.rules
        if rule.violations
    )
    assert Counter((d, i, n) for d, i, _, n in found) == violating, (found, printed)
    # The test fails where it prints problems, and passes where it prints none.
    assert status == (1 if problems else 0), (status, printed)
    return [(d, i, key) for d, i, key, _ in found]


def falls_short(finding: report_pb2.SignoffFinding) -> bool:
    """Whether `finding` falls short as the sign-off test judges it: the
    answers program's count of the shortfalls of a report of it alone
    (`answers_reading counts --check=signoff`), as a sweep counts them,
    its key, "<hazard>: <item>", or none."""
    directory = _directory()
    report = directory / "report.binpb"
    report.write_bytes(report_pb2.SignoffReport(findings=[finding]).SerializeToString())
    out = directory / "shortfalls.binpb"
    status, printed = processes.run(
        processes.ANSWERS,
        ["counts", "--check=signoff", f"--report={report}", f"--out={out}"],
        directory,
    )
    assert (status, printed) == (0, ""), (status, printed)
    keys = list(shortfalls_pb2.Shortfalls.FromString(out.read_bytes()).keys)
    assert keys in ([], [f"{finding.hazard}: {finding.item}"]), keys
    return bool(keys)


# The voltage test's problems with the voltage fixture's timed findings,
# held to the target's own figure for its transients, by PDK: each junction
# that the fixture forward-biases past its figure, which no figure of the
# target's holds, and nothing else (`test_the_voltage_check_finds_its_fixture`).
_FORWARD_BIASED = {
    "gf180mcuD": [
        (
            "MN0: forward V_DB is forward-biased past its figure, which GF180MCU's "
            "14.3 asks a block to state (ForwardBiased), marking its diffusion and "
            "ringing it, and which no entry of the exceptions file waives on "
            "gf180mcuD: MN0: forward V_DB, 0.34 V, 1.13 of 0.3 V; MN0: forward V_SB "
            "at tt, 90 °C, vdd 7.27 V, 1 ns into its period; past it for 12 % of a "
            "period, 234 ps, MN0: forward V_SB at tt, 90 °C, vdd 7.27 V"
        ),
        (
            "MN0: forward V_SB is forward-biased past its figure, which GF180MCU's "
            "14.3 asks a block to state (ForwardBiased), marking its diffusion and "
            "ringing it, and which no entry of the exceptions file waives on "
            "gf180mcuD: MN0: forward V_SB, 0.34 V, 1.13 of 0.3 V; MN0: forward V_SB "
            "at tt, 90 °C, vdd 7.27 V, 1 ns into its period; past it for 12 % of a "
            "period, 234 ps, MN0: forward V_SB at tt, 90 °C, vdd 7.27 V"
        ),
        (
            "MN1: forward V_DB is forward-biased past its figure, which GF180MCU's "
            "14.3 asks a block to state (ForwardBiased), marking its diffusion and "
            "ringing it, and which no entry of the exceptions file waives on "
            "gf180mcuD: MN1: forward V_DB, 0.01 V, inf of 0 V; MN1: forward V_SB at "
            "tt, 90 °C, vdd 7.27 V, 1 ns into its period; past it for 100 % of a "
            "period, 2 ns, MN1: forward V_SB at tt, 90 °C, vdd 7.27 V"
        ),
        (
            "MN1: forward V_SB is forward-biased past its figure, which GF180MCU's "
            "14.3 asks a block to state (ForwardBiased), marking its diffusion and "
            "ringing it, and which no entry of the exceptions file waives on "
            "gf180mcuD: MN1: forward V_SB, 0.01 V, inf of 0 V; MN1: forward V_SB at "
            "tt, 90 °C, vdd 7.27 V, 1 ns into its period; past it for 100 % of a "
            "period, 2 ns, MN1: forward V_SB at tt, 90 °C, vdd 7.27 V"
        ),
        (
            "MP0: forward V_DB is forward-biased past its figure, which GF180MCU's "
            "14.3 asks a block to state (ForwardBiased), marking its diffusion and "
            "ringing it, and which no entry of the exceptions file waives on "
            "gf180mcuD: MP0: forward V_DB, 4.003 V, 40 of 0.1 V; MP0: V_DS at tt, 90 "
            "°C, vdd 7.27 V, 1 ns into its period; past it for 97 % of a period, "
            "1.95 ns, MP0: V_DS at tt, 90 °C, vdd 7.27 V"
        ),
        (
            "MP0: forward V_SB is forward-biased past its figure, which GF180MCU's "
            "14.3 asks a block to state (ForwardBiased), marking its diffusion and "
            "ringing it, and which no entry of the exceptions file waives on "
            "gf180mcuD: MP0: forward V_SB, 0.12 V, 1.2 of 0.1 V; MP0: forward V_SB "
            "at tt, 90 °C, vdd 7.27 V, 1 ns into its period; past it for 17 % of a "
            "period, 332 ps, MP0: forward V_SB at tt, 90 °C, vdd 7.27 V"
        ),
        (
            "MP1: forward V_DB is forward-biased past its figure, which GF180MCU's "
            "14.3 asks a block to state (ForwardBiased), marking its diffusion and "
            "ringing it, and which no entry of the exceptions file waives on "
            "gf180mcuD: MP1: forward V_DB, 7.27 V, inf of 0 V; MP1: V_DS at tt, 90 "
            "°C, vdd 7.27 V, 1 ns into its period; past it for 100 % of a period, 2 "
            "ns, MP1: V_DS at tt, 90 °C, vdd 7.27 V"
        ),
        (
            "MP1: forward V_SB is forward-biased past its figure, which GF180MCU's "
            "14.3 asks a block to state (ForwardBiased), marking its diffusion and "
            "ringing it, and which no entry of the exceptions file waives on "
            "gf180mcuD: MP1: forward V_SB, 0.01 V, inf of 0 V; MP1: forward V_SB at "
            "tt, 90 °C, vdd 7.27 V, 1 ns into its period; past it for 100 % of a "
            "period, 2 ns, MP1: forward V_SB at tt, 90 °C, vdd 7.27 V"
        ),
    ],
    "sky130A": [
        (
            "MN0: forward V_SB is over its figure, which no node puts there and "
            "known_violations doesn't list on sky130A: MN0: forward V_SB, 0.34 V, "
            "1.13 of 0.3 V; MN0: forward V_SB at tt, 90 °C, vdd 6.06 V, 1 ns into "
            "its period; past it for 12 % of a period, 234 ps, MN0: forward V_SB at "
            "tt, 90 °C, vdd 6.06 V"
        ),
        (
            "MN0: forward V_DB is over its figure, which no node puts there and "
            "known_violations doesn't list on sky130A: MN0: forward V_DB, 0.34 V, "
            "1.13 of 0.3 V; MN0: forward V_SB at tt, 90 °C, vdd 6.06 V, 1 ns into "
            "its period; past it for 12 % of a period, 234 ps, MN0: forward V_SB at "
            "tt, 90 °C, vdd 6.06 V"
        ),
        (
            "MN1: forward V_SB is over its figure, which no node puts there and "
            "known_violations doesn't list on sky130A: MN1: forward V_SB, 0.01 V, "
            "inf of 0 V; MN1: forward V_SB at tt, 90 °C, vdd 6.06 V, 1 ns into its "
            "period; past it for 100 % of a period, 2 ns, MN1: forward V_SB at tt, "
            "90 °C, vdd 6.06 V"
        ),
        (
            "MN1: forward V_DB is over its figure, which dn1 puts there by NMOS "
            "forward bias, which known_violations doesn't list on sky130A: MN1: "
            "forward V_DB, 0.01 V, inf of 0 V; MN1: forward V_SB at tt, 90 °C, vdd "
            "6.06 V, 1 ns into its period; past it for 100 % of a period, 2 ns, MN1: "
            "forward V_SB at tt, 90 °C, vdd 6.06 V"
        ),
        (
            "MP0: forward V_SB is over its figure, which no node puts there and "
            "known_violations doesn't list on sky130A: MP0: forward V_SB, 0.12 V, "
            "1.2 of 0.1 V; MP0: forward V_SB at tt, 90 °C, vdd 6.06 V, 1 ns into its "
            "period; past it for 17 % of a period, 332 ps, MP0: forward V_SB at tt, "
            "90 °C, vdd 6.06 V"
        ),
        (
            "MP0: forward V_DB is over its figure, which no node puts there and "
            "known_violations doesn't list on sky130A: MP0: forward V_DB, 2.155 V, "
            "21.5 of 0.1 V; MP0: V_DS at tt, 90 °C, vdd 6.06 V, 1 ns into its "
            "period; past it for 95 % of a period, 1.91 ns, MP0: V_DS at tt, 90 °C, "
            "vdd 6.06 V"
        ),
        (
            "MP1: forward V_SB is over its figure, which no node puts there and "
            "known_violations doesn't list on sky130A: MP1: forward V_SB, 0.01 V, "
            "inf of 0 V; MP1: forward V_SB at tt, 90 °C, vdd 6.06 V, 1 ns into its "
            "period; past it for 100 % of a period, 2 ns, MP1: forward V_SB at tt, "
            "90 °C, vdd 6.06 V"
        ),
        (
            "MP1: forward V_DB is over its figure, which dp1 puts there by PMOS "
            "forward bias, which known_violations doesn't list on sky130A: MP1: "
            "forward V_DB, 12.11 V, inf of 0 V; MP1: V_DS at tt, 90 °C, vdd 6.06 V, "
            "1 ns into its period; past it for 100 % of a period, 2 ns, MP1: V_DS at "
            "tt, 90 °C, vdd 6.06 V"
        ),
    ],
}


def voltage_problems(
    report: voltages_report_pb2.VoltagesReport, peak: float, duty: float
) -> list[str]:
    """What fails the voltage test (`reading voltages`) of `report`, run as a
    block's test runs it (processes.py), of a target that lists nothing and
    gives its own figure for the transients of each class of the report's
    findings, `peak` and `duty`, with why: each problem a line, what is
    wrong with the target's figures, and each finding over its figure after
    they hold it, among them."""
    directory = _directory()
    given = directory / "voltages_report.binpb"
    given.write_bytes(report.SerializeToString())
    outputs = directory / "outputs"
    outputs.mkdir()
    classes = dict.fromkeys(
        f.device_class
        for f in [*report.supplies, *report.terminals, *report.transients]
    )
    figures = directory / "transient_figures.binpb"
    figures.write_bytes(
        exceptions_pb2.TransientFigures(
            figures=[
                exceptions_pb2.ExtractedTransientFigure(
                    device_class=c,
                    peak=peak,
                    duty=duty,
                    why="a test's",
                )
                for c in classes
            ]
        ).SerializeToString()
    )
    status, printed = processes.run(
        processes.READING,
        [
            "voltages",
            f"--report={given}",
            "--block=//t:fixture",
            f"--transient-figures={figures}",
        ],
        outputs,
    )
    _, _, failing = printed.partition("\nThe voltage check fails:\n")
    found = [line.removeprefix("  ") for line in failing.split("\n\n")[0].splitlines()]
    # The test fails where it prints problems, and passes where it prints none.
    assert status == (1 if found else 0), (status, printed)
    return found


def hazards(answers: signoff_pb2.Signoff) -> Iterator[tuple[str, Any]]:
    """Each hazard of an estimate's figures (`Signoff`), by its field's
    name, in its order, with its answer in `answers`, or None where
    `answers` leaves it unset. A hazard is a field whose message has an
    `answer`, so that `left_out`, `matching`, `package_guidelines`,
    `poly_resistance` and `spec_held_guidelines` aren't."""
    figures = signoff_pb2.Signoff.DESCRIPTOR
    assert figures is not None
    for field in figures.fields:
        kind = field.message_type
        if kind is None or "answer" not in kind.oneofs_by_name:
            continue
        name = field.name
        yield name, getattr(answers, name) if answers.HasField(name) else None


def begun(
    cell: str, pdk: str, answers: signoff_pb2.Signoff
) -> report_pb2.SignoffReport:
    """The report of `cell` on `pdk`, whose whole catalogue is `answers`
    (`signoff.load`), before any check adds its findings: each hazard that
    `answers` answers as unchecked, with its reason, in the catalogue's
    order, as the sign-off program begins its report (the crate
    `signoff_report`), for a check that runs in another program."""
    return report_pb2.SignoffReport(
        cell=cell,
        pdk=pdk,
        unchecked=[
            report_pb2.UncheckedHazard(hazard=name, reason=hazard.unchecked.reason)
            for name, hazard in hazards(answers)
            if hazard is not None and hazard.WhichOneof("answer") == "unchecked"
        ],
    )


def problems(
    hazard: str,
    answer: Any,
    drc: reports_pb2.DrcReport,
    signoff: report_pb2.SignoffReport,
    checked: Collection[str] | None = None,
    keys: Sequence[tuple[str, str, str]] = (),
) -> list[str]:
    """Why the fixture of `hazard`, of which DRC reported `drc` and the
    sign-off checks `signoff`, isn't caught as `answer`, the descriptor's
    answer to the hazard, says: none where it is. `checked` is every rule
    of the deck that the answer names, by name, where its report lists them
    (a KLayout deck's categories); `keys`, each rule that DRC found
    violating, by its deck and its item, with the key that the DRC test
    lists it under (`attributed`)."""
    kind = answer.WhichOneof("answer")
    if kind == "deck":
        deck = pdk_pb2.DeckRules.Deck.Name(answer.deck.deck)
        unknown = [
            r for r in answer.deck.rules if checked is not None and r not in checked
        ]
        keyed = {(deck, item): key for deck, item, key in keys}
        found = [item for _, item, key in keys if key == hazard]
        stray = sorted(
            rule.description
            for ran in drc.decks
            for rule in ran.rules
            if rule.violations and keyed.get((_deck(ran), _item(rule))) != hazard
        )
        named = ", ".join(answer.deck.rules) or "its rules"
        return [
            *([f"{deck} checks no {', '.join(unknown)}"] if unknown else []),
            *([] if found else [f"{deck} reports none of {named}"]),
            *([f"it breaks other rules too: {'; '.join(stray)}"] if stray else []),
        ]
    if kind == "unchecked":
        listed = report_pb2.UncheckedHazard(
            hazard=hazard, reason=answer.unchecked.reason
        )
        return [] if listed in signoff.unchecked else ["it isn't reported unchecked"]
    falling_short = [
        f for f in signoff.findings if f.hazard == hazard and falls_short(f)
    ]
    return [] if falling_short else ["Ledare's check finds nothing that falls short"]


def _fixture_file(name: str) -> bytes:
    """The file `name` of the suite's fixtures, which the build writes
    (conformance_fixtures.py)."""
    rlocation = own_path(f"ledare/signoff/fixtures/{name}")
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located).read_bytes()


class ProblemsTest(unittest.TestCase):
    """`problems`, on reports made up for it: whether this suite would
    catch a deck's renamed rule, a hazard unreported, a finding that doesn't
    fall short. Which rules an answer claims is the DRC test's
    (`attributed`), whose rule the catalogue crate's tests hold
    (catalogue_tests.rs, `an_answer_claims_its_rules_of_its_deck`)."""

    def setUp(self) -> None:
        self.klayout = signoff_pb2.Hazard(
            deck=pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC, rules=["A.1"])
        )
        self.drc = reports_pb2.DrcReport(
            cell="fixture",
            decks=[
                reports_pb2.DrcDeck(kind=pdk_pb2.DeckRules.MAGIC_DRC),
                reports_pb2.DrcDeck(
                    kind=pdk_pb2.DeckRules.KLAYOUT_DRC,
                    rules=[
                        reports_pb2.DrcRule(
                            name="A.1", description="A.1: the ratio", violations=1
                        )
                    ],
                ),
            ],
        )
        self.signoff = report_pb2.SignoffReport(cell="fixture")

    def test_the_hazards_rules_and_another_keys(self) -> None:
        """A.1 under the hazard's key catches it; under another's, the deck
        reports none of the hazard's rules, and A.1 is stray."""
        caught = [("klayout_drc ", "A.1", "antenna")]
        self.assertEqual(
            problems("antenna", self.klayout, self.drc, self.signoff, keys=caught), []
        )
        self.assertEqual(
            problems(
                "antenna",
                self.klayout,
                self.drc,
                self.signoff,
                keys=[("klayout_drc ", "A.1", "drc")],
            ),
            [
                "KLAYOUT_DRC reports none of A.1",
                "it breaks other rules too: A.1: the ratio",
            ],
        )
        # A deck of the hazard alone names no rules.
        alone = signoff_pb2.Hazard(
            deck=pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.MAGIC_ANTENNA)
        )
        self.assertEqual(
            problems("antenna", alone, self.drc, self.signoff, keys=caught),
            [],
        )
        self.assertEqual(
            problems(
                "antenna",
                alone,
                self.drc,
                self.signoff,
                keys=[("klayout_drc ", "A.1", "drc")],
            ),
            [
                "MAGIC_ANTENNA reports none of its rules",
                "it breaks other rules too: A.1: the ratio",
            ],
        )

    def test_a_rule_of_the_same_name_in_another_deck_is_stray(self) -> None:
        """Magic's A.1, which the DRC test lists under DRC's key, beside
        KLayout's, the hazard's: each by its own deck."""
        self.drc.decks[0].rules.add(
            name="A.1", description="A.1: the ratio", violations=1
        )
        keys = [("magic_drc ", "A.1", "drc"), ("klayout_drc ", "A.1", "antenna")]
        self.assertEqual(
            problems("antenna", self.klayout, self.drc, self.signoff, keys=keys),
            ["it breaks other rules too: A.1: the ratio"],
        )

    def test_a_drc_test_that_passes_what_it_prints_fails_is_refused(self) -> None:
        """The DRC test's words of an unlisted violation, printed by a
        program that exits 0: no attribution is read of a test that
        passed."""
        drc = reports_pb2.DrcReport(
            cell="fixture",
            decks=[
                reports_pb2.DrcDeck(
                    kind=pdk_pb2.DeckRules.KLAYOUT_DRC,
                    rules=[reports_pb2.DrcRule(name="A.1", violations=1)],
                )
            ],
        )
        stand_in = _directory() / "passing.sh"
        stand_in.write_text(
            "#!/bin/sh\ncat <<'END'\n\nThe DRC check fails:\n"
            "  A.1 fails, 1 violation(s) of klayout_drc , which known_violations "
            "doesn't list for drc on gf180mcuD\nEND\nexit 0\n"
        )
        stand_in.chmod(0o755)
        with mock.patch.object(programs, "located", return_value=stand_in):
            with self.assertRaises(AssertionError):
                attributed(drc, _directory())

    def test_a_violation_that_the_drc_test_leaves_unattributed_is_refused(
        self,
    ) -> None:
        """A.1 of two decks, of which the DRC test's words attribute one: the
        other's violation is no attribution's, so none is read."""
        drc = reports_pb2.DrcReport(
            cell="fixture",
            decks=[
                reports_pb2.DrcDeck(
                    kind=kind,
                    rules=[reports_pb2.DrcRule(name="A.1", violations=1)],
                )
                for kind in (
                    pdk_pb2.DeckRules.MAGIC_DRC,
                    pdk_pb2.DeckRules.KLAYOUT_DRC,
                )
            ],
        )
        stand_in = _directory() / "one.sh"
        stand_in.write_text(
            "#!/bin/sh\ncat <<'END'\n\nThe DRC check fails:\n"
            "  A.1 fails, 1 violation(s) of klayout_drc , which known_violations "
            "doesn't list for antenna on gf180mcuD\nEND\nexit 1\n"
        )
        stand_in.chmod(0o755)
        with mock.patch.object(programs, "located", return_value=stand_in):
            with self.assertRaises(AssertionError):
                attributed(drc, _directory())

    def test_every_named_rule_is_one_that_the_deck_checks(self) -> None:
        """A rule that the fixture doesn't break must still be one of the
        deck's, so that a rename of any rule that an answer names fails."""
        both = signoff_pb2.Hazard()
        both.CopyFrom(self.klayout)
        both.deck.rules.append("A.2")
        caught = [("klayout_drc ", "A.1", "antenna")]
        self.assertEqual(
            problems(
                "antenna", both, self.drc, self.signoff, ["A.1", "A.2"], keys=caught
            ),
            [],
        )
        self.assertEqual(
            problems(
                "antenna", both, self.drc, self.signoff, ["A.1", "B.2"], keys=caught
            ),
            ["KLAYOUT_DRC checks no A.2"],
        )

    def test_an_unchecked_hazard_is_reported_with_its_reason(self) -> None:
        unchecked = signoff_pb2.Hazard(unchecked=pdk_pb2.Unchecked(reason="no rule"))
        self.assertEqual(
            problems("antenna", unchecked, self.drc, self.signoff),
            ["it isn't reported unchecked"],
        )
        self.signoff.unchecked.add(hazard="antenna", reason="no rule")
        self.assertEqual(problems("antenna", unchecked, self.drc, self.signoff), [])

    def test_ledares_check_finds_what_falls_short(self) -> None:
        figures = pdk_pb2.TapDistance(limits=pdk_pb2.TapDistances())
        self.assertEqual(
            problems("tap_distance", figures, self.drc, self.signoff),
            ["Ledare's check finds nothing that falls short"],
        )
        self.signoff.findings.add(hazard="tap_distance", value=5, limit=6, ratio=0.8)
        self.assertEqual(
            problems("tap_distance", figures, self.drc, self.signoff),
            ["Ledare's check finds nothing that falls short"],
        )
        self.signoff.findings.add(hazard="tap_distance", value=7, limit=6, ratio=1.2)
        self.assertEqual(problems("tap_distance", figures, self.drc, self.signoff), [])


class ConformanceTest(unittest.TestCase):
    """The fixtures on the PDK."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load(PDK)
        # The catalogue as the checks' programs read it: with what the PDK
        # leaves out of their figures filled from Ledare's estimates.
        estimated = check_estimates.load(
            self.pdk,
            (
                "matching",
                "narrow_poly",
                "poly_currents",
                "voltages",
                *check_estimates.SIGNOFF_ANSWERS,
            ),
            estimates_pb2.PdkEstimate,
        )
        self.answers = check_estimates.filled(
            signoff_lib.answers(self.pdk), estimated
        ).answers
        self.directory = Path(tempfile.mkdtemp())

    def _listed(self, key: str) -> None:
        """Skips the test where the PDK's list names no check `key`."""
        if key not in LISTED:
            self.skipTest(f"{PDK}'s list names no {key}")

    def _report(self, case: str) -> report_pb2.SignoffReport:
        """The sign-off report of the fixture `case` on the PDK, as the
        sign-off checks' action writes it, by the PDK's whole catalogue with
        Ledare's estimates, which the build wrote of the suite's fixtures
        (conformance_fixtures.py)."""
        found = _fixture_file(f"{case}_{self.pdk.name}.report.binpb")
        return report_pb2.SignoffReport.FromString(found)

    def _drc(self, hazard: str) -> tuple[reports_pb2.DrcReport, Path]:
        """DRC's report of the fixture of `hazard`, drawn here, where a deck
        answers the hazard, and the directory of the decks' files."""
        fixture = hazard_fixtures.FIXTURES[hazard](self.pdk)
        workdir = self.directory / hazard
        path = self.directory / f"{hazard}.gds"
        gds.write(fixture.cell, Tech(self.pdk), path)
        return drc_check.drc_report(self.pdk, path, workdir), workdir

    def _resistor_currents(
        self, case: str, hazard: str
    ) -> resistor_currents_report_pb2.ResistorCurrentsReport:
        """The report that the program of `hazard`, the resistor current
        check's or its guideline's, writes of the fixture `case` on the PDK,
        as its action writes it, which the build wrote of the suite's
        fixtures (conformance_fixtures.py)."""
        found = _fixture_file(f"{case}_{self.pdk.name}.{hazard}_report.binpb")
        return resistor_currents_report_pb2.ResistorCurrentsReport.FromString(found)

    def _answered_unchecked(
        self, case: str, hazard: str, answer: signoff_pb2.ResistorCurrents
    ) -> None:
        """That the program of `hazard` reports the fixture `case` unchecked
        where the PDK answers the hazard so, by the answer's reason."""
        if answer.WhichOneof("answer") != "unchecked":
            return
        report = self._resistor_currents(case, hazard)
        self.assertEqual(
            report.unchecked,
            f"{self.pdk.name} answers it unchecked: {answer.unchecked.reason}",
        )
        self.assertEqual(list(report.resistors), [])

    def test_begun_is_the_program_s_beginning(self) -> None:
        """`begun` begins a report as the program does: of the tap
        distance's fixture, the program's report's cell, PDK and unchecked
        hazards, two or more, in the catalogue's order, the whole message
        that `begun` gives of the same names and the catalogue that the
        program read, filled from Ledare's estimates."""
        self._listed("tap_distance")
        found = self._report("tap_distance")
        self.assertGreaterEqual(len(found.unchecked), 2)
        self.assertNotEqual(found.cell, found.pdk)
        program = report_pb2.SignoffReport(
            cell=found.cell, pdk=found.pdk, unchecked=found.unchecked
        )
        answers = signoff_pb2.Signoff.FromString(
            _fixture_file(f"{self.pdk.name}.answers.binpb")
        )
        self.assertEqual(
            begun(found.cell, found.pdk, answers).SerializeToString(),
            program.SerializeToString(),
        )

    def test_the_tap_distance_is_the_nmos_s_around_the_well(self) -> None:
        """The tap distance's fixture falls short by its NMOS, by about
        TAP_REACH of the least distance that the rules allow, as the path
        from its furthest point goes around the well: on gf180mcuD within
        DF.13 and DF.14's 20 um, so that only LU.3's 15 um, by the well
        within 1 um of it, finds it; on sky130A, SkyWater's 6 um."""
        self._listed("tap_distance")
        signoff = self._report("tap_distance")
        (finding,) = [f for f in signoff.findings if f.hazard == "tap_distance"]
        self.assertEqual(finding.item, "M1")
        self.assertEqual(finding.limit, {"gf180mcuD": 15, "sky130A": 6}[self.pdk.name])
        self.assertAlmostEqual(finding.ratio, hazard_fixtures.TAP_REACH, delta=0.08)
        self.assertLess(finding.value, 20)
        if self.pdk.name == "gf180mcuD":
            self.assertLess(finding.well_space_um, 1)

    def test_the_well_bias_is_each_body_s(self) -> None:
        """The well bias's fixture falls short by each of its devices where
        Ledare's check answers the hazard: the PMOS's n-well on a signal
        port, the NMOS's substrate on the supply, the P+ diode's n-well, its
        cathode, on a bias port, and the N+ diode's substrate, its anode, on
        the supply. The four are the same on both PDKs, as the checks' programs
        read the catalogue: gf180mcuD's answers the hazard by LU.9 and LU.10,
        and sky130A's, which answers it unchecked (SkyWater's latch-up rules
        being under NDA), is filled from Ledare's estimate of the same two,
        `estimated_well_bias` (the PDK's estimates file). Only a
        catalogue left unchecked with no estimate, which this test doesn't
        read, would find none and list the hazard unchecked."""
        self._listed("well_bias")
        signoff = self._report("well_bias")
        found = {f.item: f.context for f in signoff.findings if f.hazard == "well_bias"}
        answer = self.answers.well_bias
        if answer.WhichOneof("answer") != "limits":
            self.assertEqual(found, {})
            self.assertIn("well_bias", [u.hazard for u in signoff.unchecked])
            return
        self.assertEqual(
            found,
            {
                "M1": "its body, an n-well, on w, a SIGNAL port; "
                f"{answer.limits.n_well} asks for a SUPPLY port's net",
                "M2": "its body, the substrate, on vdd, a SUPPLY port; "
                f"{answer.limits.substrate} asks for a GROUND port's net",
                "D1": "its body, an n-well, on vb, a BIAS port; "
                f"{answer.limits.n_well} asks for a SUPPLY port's net",
                "D2": "its body, the substrate, on vdd, a SUPPLY port; "
                f"{answer.limits.substrate} asks for a GROUND port's net",
            },
        )

    def test_the_device_sizes_are_the_nmos_s(self) -> None:
        """The device sizes' fixture falls short by its NMOS, longer than
        its models' bins hold, where the PDK answers its class by them."""
        self._listed("device_sizes")
        signoff = self._report("device_sizes")
        found = {
            f.item: f.context for f in signoff.findings if f.hazard == "device_sizes"
        }
        (core,) = [
            c
            for c in self.answers.device_sizes.limits.mosfets
            if c.device_class == "core"
        ]
        if core.WhichOneof("allowed") != "model_bins":
            self.assertEqual(found, {})
            return
        self.assertEqual(list(found), ["M1"])
        self.assertIn("are in no bin of", found["M1"])
        self.assertIn("device_sizes", signoff.checked)

    def test_the_tap_contacts_are_the_substrate_s(self) -> None:
        """The tap contacts' fixture falls short in the substrate, its taps'
        contacts about a third of the figure against its NMOS's channel,
        where Ledare's check answers the hazard, gf180mcuD's LU.7; sky130A
        answers it unchecked."""
        self._listed("tap_contacts")
        signoff = self._report("tap_contacts")
        found = [f for f in signoff.findings if f.hazard == "tap_contacts"]
        answer = self.answers.tap_contacts
        if answer.WhichOneof("answer") != "limits":
            self.assertEqual(found, [])
            self.assertIn("tap_contacts", [u.hazard for u in signoff.unchecked])
            return
        (finding,) = found
        self.assertEqual(finding.item, "substrate")
        self.assertTrue(finding.at_least)
        self.assertEqual(finding.limit, 100 * answer.limits.at_least_fraction)
        self.assertGreater(finding.ratio, 2)

    def test_the_contact_coverage_is_the_source_s_and_the_stub_s(self) -> None:
        """The contact coverage's fixture falls short by its source's
        diffusion run on beyond its contacts, and by its stub of the lowest
        conductor where the answer bounds that conductor, where Ledare's
        check answers the hazard: sky130A's licon.12 and li.2, and gf180mcuD's
        DMF.4 by Ledare's estimate, of the sources and drains alone."""
        self._listed("contact_coverage")
        signoff = self._report("contact_coverage")
        found = {
            f.item: f.value
            for f in signoff.findings
            if f.hazard == "contact_coverage" and falls_short(f)
        }
        answer = self.answers.contact_coverage
        if answer.WhichOneof("answer") != "limits":
            self.assertEqual(found, {})
            self.assertIn("contact_coverage", [u.hazard for u in signoff.unchecked])
            return
        lowest = Tech(self.pdk).cut("contact").above
        bounded = lowest in [c.layer for c in answer.limits.conductors]
        self.assertEqual(
            sorted(found), sorted(["b: diff", *([f"b: {lowest}"] if bounded else [])])
        )
        self.assertGreaterEqual(found["b: diff"], hazard_fixtures.UNCONTACTED_NM / 1000)
        if bounded:
            self.assertGreaterEqual(found[f"b: {lowest}"], hazard_fixtures.STUB_WIDTHS)

    def test_the_redundant_cuts_are_every_single_cut_s(self) -> None:
        """The redundant cuts' fixture's connections by one cut, where
        Ledare's check answers the hazard, sky130A's x.18 and gf180mcuD's
        notes on single cuts, each held whether or not a second fits: its
        pad's, between m1 and m2, where more fit, and its least NMOS's
        source's and drain's, a cut each up to m1; its gate's head, two
        cuts, passes. A second cut on the pad passes it, and the cell's
        statement that their net keeps single cuts is the answer to them
        all, which the report lists apart, with no finding."""
        self._listed("redundant_cuts")
        signoff = self._report("redundant_cuts")
        found = {
            f.item: f.context for f in signoff.findings if f.hazard == "redundant_cuts"
        }
        answer = self.answers.redundant_cuts
        if answer.WhichOneof("answer") != "limits":
            self.assertEqual(found, {})
            self.assertIn("redundant_cuts", [u.hazard for u in signoff.unchecked])
            return
        tech = Tech(self.pdk)
        via = tech.cut_between("m1", "m2")
        (contact,) = [c for c in answer.limits.cuts if tech.cut(c).above == "m1"]
        self.assertEqual(sorted(found), sorted([f"b: {via.name}", f"b: {contact}"]))
        self.assertIn(f"a connection by one {via.name}", found[f"b: {via.name}"])
        self.assertIn(f"2 connections by one {contact}", found[f"b: {contact}"])
        self.assertEqual(list(signoff.stated), [])
        # The fixture's cell with a second cut on the pad, a pitch in from
        # its one, and with the statement that b keeps single cuts
        # (conformance_fixtures.py's `redundant_cuts_two` and
        # `redundant_cuts_stated`).
        reports = [
            self._report(case)
            for case in ("redundant_cuts_two", "redundant_cuts_stated")
        ]
        # With two cuts, the pad's connection passes and the NMOS's are
        # held; stated, none is held, and the report lists each item apart,
        # with how many and the statement's reason.
        self.assertEqual(
            [
                [f.item for f in r.findings if f.hazard == "redundant_cuts"]
                for r in reports
            ],
            [[f"b: {contact}"], []],
        )
        self.assertEqual(list(reports[0].stated), [])
        self.assertEqual(
            [(s.item, s.cuts, s.why) for s in reports[1].stated],
            sorted(
                [(f"b: {via.name}", 1, "a test's"), (f"b: {contact}", 2, "a test's")]
            ),
        )

    def test_the_matched_cuts_are_the_matched_pair_s(self) -> None:
        """The matched cuts' fixture's pair, drawn with the descriptor's
        own metal over its cuts, falls short where Ledare's check answers
        the hazard: on gf180mcuD, CO.6iii, each device's worst contact 5 nm,
        CO.6's least, against 0.12 um; on sky130A, TCONOVLP, each device's
        mcons flush with its li, ct.4's 0, against 0.12 um, a ratio without
        end; the same pair unmatched isn't held."""
        self._listed("matched_cuts")
        signoff = self._report("matched_cuts")
        found = [f for f in signoff.findings if f.hazard == "matched_cuts"]
        answer = self.answers.matched_cuts
        if answer.WhichOneof("answer") != "limits":
            self.assertEqual(found, [])
            self.assertIn("matched_cuts", [u.hazard for u in signoff.unchecked])
            return
        cut, value, ratio = {
            "gf180mcuD": ("contact", 0.005, 24),
            "sky130A": ("mcon", 0, math.inf),
        }[self.pdk.name]
        self.assertEqual(sorted(f.item for f in found), [f"M1: {cut}", f"M2: {cut}"])
        for finding in found:
            self.assertAlmostEqual(finding.value, value)
            self.assertAlmostEqual(finding.limit, 0.12)
            self.assertAlmostEqual(finding.ratio, ratio)
            self.assertTrue(finding.at_least and finding.may_equal)
            self.assertEqual(finding.guideline, answer.guideline)
        report = self._report("matched_cuts_unmatched")
        self.assertEqual([f for f in report.findings if f.hazard == "matched_cuts"], [])
        self.assertIn("matched_cuts", report.checked)

    def test_the_mos_capacitors_are_the_nmos_s(self) -> None:
        """The MOS capacitors' fixture falls short by its NMOS, its gate
        area over the figure, where Ledare's check answers the hazard: on
        both PDKs, by Ledare's estimate, which the finding names."""
        self._listed("mos_capacitor_area")
        signoff = self._report("mos_capacitor_area")
        found = [f for f in signoff.findings if f.hazard == "mos_capacitor_area"]
        answer = self.answers.mos_capacitor_area
        if answer.WhichOneof("answer") != "limits":
            self.assertEqual(found, [])
            self.assertIn("mos_capacitor_area", [u.hazard for u in signoff.unchecked])
            return
        (finding,) = found
        self.assertEqual(finding.item, "MOS capacitors")
        area = (
            hazard_fixtures.MOS_CAPACITOR_FINGERS
            * hazard_fixtures.MOS_CAPACITOR_WIDTH_NM
            * hazard_fixtures.MOS_CAPACITOR_LENGTH_NM
            / 1e6
        )
        self.assertAlmostEqual(finding.value, area, places=6)
        self.assertEqual(finding.limit, value_in(answer.limits.at_most, "um^2"))
        self.assertGreater(finding.ratio, 1)
        self.assertEqual(finding.estimate, "estimated_mos_capacitor_area")

    def test_the_speed_critical_fanout_is_the_stated_net_s(self) -> None:
        """The speed-critical fanout's fixture falls short by its stated
        net, one device over the figure, where Ledare's check answers the
        hazard: gf180mcuD's by GF180MCU's 14.1.4.1 c, sky130A's by Ledare's
        estimate of it, which the finding names."""
        self._listed("speed_critical_fanout")
        signoff = self._report("speed_critical_fanout")
        found = [f for f in signoff.findings if f.hazard == "speed_critical_fanout"]
        answer = self.answers.speed_critical_fanout
        if answer.WhichOneof("answer") != "limits":
            self.assertEqual(found, [])
            self.assertIn(
                "speed_critical_fanout", [u.hazard for u in signoff.unchecked]
            )
            return
        (finding,) = found
        self.assertEqual(finding.item, "g")
        self.assertEqual(finding.value, hazard_fixtures.FANOUT_DEVICES)
        self.assertEqual(finding.limit, answer.limits.at_most)
        self.assertGreater(finding.ratio, 1)
        filled = signoff_lib.answers(self.pdk).speed_critical_fanout
        self.assertEqual(
            finding.estimate,
            "" if filled.HasField("limits") else "estimated_speed_critical_fanout",
        )

    def test_the_routing_over_resistors_is_the_resistor_s(self) -> None:
        """The routing over resistors' fixture falls short by its resistor,
        under x's m3 wire, where Ledare's check answers the hazard, sky130A's
        rcx.rst; gf180mcuD answers it unchecked, as GF180MCU asks it of
        matched resistors alone, which the matching test holds."""
        self._listed("routing_over_resistors")
        signoff = self._report("routing_over_resistors")
        found = [f for f in signoff.findings if f.hazard == "routing_over_resistors"]
        answer = self.answers.routing_over_resistors
        if answer.WhichOneof("answer") != "limits":
            self.assertEqual(found, [])
            self.assertIn(
                "routing_over_resistors", [u.hazard for u in signoff.unchecked]
            )
            return
        (finding,) = found
        self.assertEqual(finding.item, "R")
        self.assertRegex(finding.context, r"^[\d.]+ % of a strip's body under m3 of x$")
        self.assertEqual(finding.source, answer.source)
        self.assertTrue(finding.guideline)
        self.assertIn("routing_over_resistors", signoff.checked)

    def test_each_fixture_is_caught_as_its_hazard_is_answered(self) -> None:
        """Each fixture, as its hazard is answered: by Ledare's check or as
        unchecked, the program's report of it; by a deck, DRC's of it, drawn
        here, beside the program's report of it."""
        for hazard in hazard_fixtures.FIXTURES:
            if hazard not in LISTED:
                continue
            with self.subTest(hazard=hazard):
                answer = getattr(self.answers, hazard)
                if answer.WhichOneof("answer") != "deck":
                    signoff = self._report(hazard)
                    drc = reports_pb2.DrcReport(cell=signoff.cell)
                    self.assertEqual(problems(hazard, answer, drc, signoff), [])
                    continue
                drc, workdir = self._drc(hazard)
                # The program's report of it too, which the deck's verdict
                # doesn't read: the program measures the fixture without
                # failing, as the suite ran it on every fixture.
                signoff = self._report(hazard)
                # KLayout's report lists every rule that its deck checked.
                lyrdb = workdir / "klayout_drc" / "drc.lyrdb"
                checked = (
                    klayout_report.read_klayout_categories(lyrdb)
                    if answer.deck.deck == pdk_pb2.DeckRules.KLAYOUT_DRC
                    else None
                )
                # The rules that the DRC test lists under the hazard's key,
                # as the PDK's answer claims them.
                keys = attributed(drc, workdir)
                self.assertEqual(
                    problems(hazard, answer, drc, signoff, checked, keys), [], drc
                )

    def test_a_diode_repairs_the_antenna_fixture(self) -> None:
        """The antenna fixture, which breaks the antenna rule that the PDK's
        answer names (`test_each_fixture_is_caught_as_its_hazard_is_answered`),
        breaks no rule with an N+ diode on its long wire's net beside its
        first gate, in its cell or in a cell of its own that the fixture
        places: each deck credits the diode's area, in its cell's
        hierarchy too; and Ledare's sign-off checks measure it without
        error."""
        self._listed("antenna")
        before, _ = self._drc("antenna")
        self.assertGreater(before.violations, 0)
        for name, in_child in (("in_cell", False), ("in_child", True)):
            with self.subTest(name):
                fixture = hazard_fixtures.repaired_antenna(self.pdk, in_child)
                signoff = self._report(f"repaired_{name}")
                self.assertEqual(list(signoff.errors), [])
                path = self.directory / f"repaired_{name}.gds"
                gds.write(fixture.cell, Tech(self.pdk), path)
                drc = drc_check.drc_report(
                    self.pdk, path, self.directory / f"repaired_{name}"
                )
                self.assertEqual(drc.violations, 0, drc)

    def test_the_drc_test_attributes_a_rule_of_each_deck_apart(self) -> None:
        """A rule of one name in two decks, the deck that the antenna's
        answer names and another: the DRC test lists the answer's deck's
        under the hazard's key and the other's under DRC's, each attributed
        by its deck."""
        self._listed("antenna")
        answer = self.answers.antenna
        if answer.WhichOneof("answer") != "deck" or not answer.deck.rules:
            self.skipTest(f"{self.pdk.name} answers the antenna by no named rule")
        rule = answer.deck.rules[0]
        other = (
            pdk_pb2.DeckRules.MAGIC_DRC
            if answer.deck.deck == pdk_pb2.DeckRules.KLAYOUT_DRC
            else pdk_pb2.DeckRules.KLAYOUT_DRC
        )
        drc = reports_pb2.DrcReport(
            cell="fixture",
            pdk=self.pdk.name,
            violations=2,
            decks=[
                reports_pb2.DrcDeck(
                    kind=kind,
                    rules=[
                        reports_pb2.DrcRule(
                            name=rule, description=f"{rule}: a test's", violations=1
                        )
                    ],
                )
                for kind in (other, answer.deck.deck)
            ],
        )
        self.assertEqual(
            attributed(drc, _directory()),
            [
                (_deck(drc.decks[0]), rule, "drc"),
                (_deck(drc.decks[1]), rule, "antenna"),
            ],
        )

    def test_every_hazard_that_a_deck_answers_has_a_fixture(self) -> None:
        """A deck's answer is a claim that only this suite checks."""
        for hazard, answer in hazards(self.answers):
            if hazard not in LISTED:
                continue
            if answer is not None and answer.WhichOneof("answer") == "deck":
                with self.subTest(hazard=hazard):
                    self.assertIn(hazard, hazard_fixtures.FIXTURES)

    def test_the_matched_sizes_are_the_fixture_s(self) -> None:
        """The matched sizes' fixture, a moderate pair of the least NMOS,
        falls short of the matching test's non-minimum size where the PDK
        states a multiple of the least, gf180mcuD's MP.9, by its length, or
        Ledare estimates one, sky130A's by GF180MCU's; a PDK that answers it
        unchecked, with no estimate, has no such rule in its report."""
        fixture = hazard_fixtures.matched_sizes(self.pdk)
        report = matching_program.report(
            fixture.cell,
            fixture.circuit,
            self.pdk,
            filled=check_estimates.Filled(self.answers, ()),
        )
        (group,) = report.groups
        found = [r for r in group.rules if r.rule == "non_minimum_size"]
        if self.answers.matching.sizes.WhichOneof("answer") != "least_multiple":
            self.assertEqual(found, [])
            self.assertEqual(
                self.answers.matching.sizes.WhichOneof("answer"), "unchecked"
            )
            return
        (rule,) = found
        self.assertFalse(rule.passed)
        self.assertEqual(rule.limit, self.answers.matching.sizes.least_multiple)
        self.assertLess(rule.value, rule.limit)
        self.assertIn("the L of M1 and M2", rule.detail)

    def test_the_voltage_check_finds_its_fixture(self) -> None:
        """The voltage check, which reads no layout, as the descriptor
        answers its hazard: by its figures, and Ledare's estimates of those
        that it leaves out, every one of them exceeded in the fixture's DC
        states and at a time of its activities' periods, and the use's
        supply beyond a class's figures of the descriptor's; or as
        unchecked."""
        self._listed("voltages")
        answer = self.answers.voltages
        signoff = begun("voltages", self.pdk.name, self.answers)
        # The fixture puts each quantity that the check holds beyond its
        # figure, so that it reaches every figure only if the check's
        # quantities hold every figure that a descriptor can give, which
        # voltages_fixtures_test.rs's `the_quantities_hold_every_figure`
        # holds of the crate.
        if answer.WhichOneof("answer") == "limits":
            # Beyond each figure that the check holds, its estimates' too,
            # measured as the check measures a block, the use's highest
            # supply against the PDK's figures alone: the report that the
            # check's program writes of the suite's fixture, as its action
            # writes it (conformance_fixtures.py's `_voltage`).
            measured = voltages_report_pb2.VoltagesReport.FromString(
                _fixture_file(f"voltage_{self.pdk.name}.voltages_report.binpb")
            )
            self.assertEqual(measured.error, "")
            found = [*measured.supplies, *measured.terminals, *measured.transients]
            within = [f.item for f in found if not f.unchecked and not f.over]
            self.assertEqual(within, [], "figures that the check holds no quantity to")
            # Over a period, each stays past its figure for a time that the
            # check measures, by which a block's own figure for its class's
            # transients holds every quantity but a junction's forward bias,
            # on each PDK, at every figure of the descriptor and estimate.
            transients = [f for f in found if f.HasField("time_s") and not f.unchecked]
            self.assertTrue(transients)
            for finding in transients:
                with self.subTest(item=finding.item):
                    self.assertGreater(finding.past.fraction, 0)
                    self.assertLessEqual(finding.past.fraction, 1)
            # No figure of the target's is refused, and none of the fixture's
            # transients stays over its figure once the target's holds it but
            # each junction that it forward-biases past its figure, which the
            # target's figure doesn't hold: no overshoot.
            # The measured report of its timed findings alone, which the
            # target's figures hold.
            timed = voltages_report_pb2.VoltagesReport()
            timed.CopyFrom(measured)
            for field in ("supplies", "terminals", "transients"):
                timed.ClearField(field)
            timed.transients.extend(transients)
            self.assertEqual(
                voltage_problems(timed, 1e6, 1.0), _FORWARD_BIASED[self.pdk.name]
            )
            signoff.findings.extend(
                report_pb2.SignoffFinding(
                    hazard="voltages",
                    item=f.item,
                    value=f.volts,
                    limit=f.limit_v,
                    ratio=f.ratio,
                    unit="V",
                    state=f.state,
                    condition=f.condition,
                    source=answer.source,
                )
                for f in found
                if not f.unchecked
            )
        self.assertEqual(
            problems("voltages", answer, reports_pb2.DrcReport(), signoff), []
        )

    def test_the_electromigration_check_finds_its_fixture(self) -> None:
        """The electromigration check, as the PDK answers its hazard: by its
        limits, and Ledare's estimates of those that it leaves out, a column
        above its hottest and an unlimited layer's figures, the fixture's
        current exceeding at each column a wire's or a cut's limit, and
        every layer's that an estimate gives there, sky130A's licon at 90
        and 125 °C; or as unchecked."""
        self._listed("electromigration")
        answer = self.answers.electromigration
        signoff = begun("electromigration", self.pdk.name, self.answers)
        if answer.WhichOneof("answer") == "limits":
            # As the check's program fills them, with every estimate.
            estimated = check_estimates.load(
                self.pdk,
                ("electromigration",),
                estimate_part_pb2.EstimatePart,
            )
            planned = {
                e.name
                for e in check_estimates.load(
                    self.pdk,
                    ("electromigration",),
                    estimate_part_pb2.EstimatePart,
                    planned_only=True,
                )
            }
            filled = limits_of(
                self.pdk,
                [e for e in estimated if e.name in planned],
                [e for e in estimated if e.name not in planned],
            )
            tech = Tech(filled.pdk)
            fixture = fixtures.electromigration_fixture(self.pdk)
            (currents,) = fixture.states.values()
            columns = filled.pdk.descriptor.signoff.electromigration.limits.columns
            for column in columns:
                celsius = value_in(column.temperature, "degC")
                with self.subTest(at=celsius):
                    # The fixture's currents at a use at the column's
                    # temperature, at every condition, its program run as a
                    # sweep runs it.
                    readings = pool_readings.of_spec(
                        inverter_spec(celsius=celsius, pdk=self.pdk, scales=(1.0,)),
                        "//t:inverter",
                        self.pdk.name,
                        "electromigration",
                        currents=lambda spec, conditions: {
                            At("midway", c.describe()): currents for c in conditions
                        },
                    )
                    measured = measure_target(
                        fixture.cell,
                        fixture.package,
                        tech,
                        readings,
                        "//t:inverter",
                        limits=filled,
                        in_process=True,
                    )
                    self.assertEqual(measured.error, "")
                    over = [
                        (net.net, layer)
                        for net in measured.nets
                        for layer in net.layers
                        if layer.over
                    ]
                    self.assertTrue(over, "no wire or cut over its limit")
                    figure = check_estimates.column_figure(celsius)
                    estimated_layers = {
                        fill.place[1]
                        for fill in filled.filled.of(check_estimates.ELECTROMIGRATION)
                        if fill.place[0] == figure and len(fill.place) > 1
                    }
                    self.assertLessEqual(
                        estimated_layers,
                        {layer.layer for _, layer in over},
                        "an estimate's layer that the fixture doesn't exceed",
                    )
                    signoff.findings.extend(
                        report_pb2.SignoffFinding(
                            hazard="electromigration",
                            item=f"{net}: {layer.layer}",
                            value=layer.worst.value_ma,
                            limit=layer.worst.limit_ma,
                            ratio=layer.worst.ratio,
                            unit="mA",
                            condition=f"{celsius:g} °C",
                            source=answer.source,
                        )
                        for net, layer in over
                    )
            if self.pdk.name == "sky130A":
                # The column above 90 °C, and licon's figures in both.
                self.assertEqual(
                    [value_in(c.temperature, "degC") for c in columns], [90, 125]
                )
                self.assertNotIn("contact", tech.unlimited)
        self.assertEqual(
            problems("electromigration", answer, reports_pb2.DrcReport(), signoff),
            [],
        )

    def test_the_resistor_current_check_finds_its_fixture(self) -> None:
        """The resistor current check, which reads no layout, as the PDK
        answers its hazard: by its figures, every one of them exceeded in
        the fixture's DC states; or as unchecked."""
        self._listed("resistor_currents")
        answer = self.answers.resistor_currents
        signoff = begun("resistor_currents", self.pdk.name, self.answers)
        if answer.WhichOneof("answer") == "limits":
            report = self._resistor_currents("resistors", "resistor_currents")
            self.assertEqual(report.error, "")
            found = list(report.resistors)
            self.assertTrue(found)
            within = [f.item for f in found if not f.unchecked and not f.over]
            self.assertEqual(within, [], "figures that the check holds no current to")
            signoff.findings.extend(
                report_pb2.SignoffFinding(
                    hazard="resistor_currents",
                    item=f.item,
                    value=f.ma_per_um,
                    limit=f.limit_ma_per_um,
                    ratio=f.ratio,
                    unit="mA/um",
                    state=f.state,
                    condition=f.condition,
                    source=answer.source,
                )
                for f in found
                if not f.unchecked
            )
        else:
            self._answered_unchecked("resistors", "resistor_currents", answer)
        self.assertEqual(
            problems("resistor_currents", answer, reports_pb2.DrcReport(), signoff),
            [],
        )

    def test_the_preferred_resistor_current_check_finds_its_fixture(self) -> None:
        """The guideline beside it, the current that the PDK prefers, as the
        PDK answers it: by its figures, every one of them exceeded in the
        fixture's DC states, which the figure that the resistor current
        check holds, a higher one, holds within it; or as unchecked."""
        self._listed("preferred_resistor_currents")
        answer = self.answers.preferred_resistor_currents
        hazard = "preferred_resistor_currents"
        signoff = begun(hazard, self.pdk.name, self.answers)
        if answer.WhichOneof("answer") == "limits":
            self.assertTrue(answer.guideline)
            report = self._resistor_currents("preferred_resistors", hazard)
            self.assertEqual(report.error, "")
            found = list(report.resistors)
            self.assertTrue(found)
            within = [f.item for f in found if not f.unchecked and not f.over]
            self.assertEqual(within, [], "figures that the check holds no current to")
            # Over what the PDK prefers, and within its figure: a case that
            # the guideline alone finds.
            higher = self._resistor_currents("preferred_resistors", "resistor_currents")
            self.assertEqual(higher.error, "")
            over = [f.item for f in higher.resistors if f.over]
            self.assertEqual(over, [], "the fixture exceeds the higher figure too")
            signoff.findings.extend(
                report_pb2.SignoffFinding(
                    hazard=hazard,
                    item=f.item,
                    value=f.ma_per_um,
                    limit=f.limit_ma_per_um,
                    ratio=f.ratio,
                    unit="mA/um",
                    state=f.state,
                    condition=f.condition,
                    source=answer.source,
                    guideline=True,
                )
                for f in found
                if not f.unchecked
            )
        else:
            self._answered_unchecked("preferred_resistors", hazard, answer)
        self.assertEqual(problems(hazard, answer, reports_pb2.DrcReport(), signoff), [])

    def test_the_high_voltage_wells_check_finds_its_fixture(self) -> None:
        """The high-voltage wells' check, which reads the drawn marker, as
        the PDK answers its hazard: by its rule, which the fixture's well,
        drawn without the marker on a net above the rule's voltage, falls
        short of; or as unchecked."""
        self._listed("high_voltage_wells")
        answer = self.answers.high_voltage_wells
        signoff = begun("high_voltage_wells", self.pdk.name, self.answers)
        # The report that the check's program writes of the suite's fixture,
        # of its cells, as its action writes it (conformance_fixtures.py).
        report = high_voltage_wells_report_pb2.HighVoltageWellsReport.FromString(
            _fixture_file(
                f"high_voltage_well_{self.pdk.name}.high_voltage_wells_report.binpb"
            )
        )
        if answer.WhichOneof("answer") == "limits":
            self.assertEqual(report.error, "")
            # The fixture's one well, on w, whose net the check holds.
            self.assertEqual(report.well_count, 1)
            self.assertEqual([(f.item, f.wells) for f in report.wells], [("w", 1)])
            found = list(report.wells)
            # A rule's finding has no value, limit or ratio: each falls short.
            signoff.findings.extend(
                report_pb2.SignoffFinding(
                    hazard="high_voltage_wells",
                    item=f.item,
                    state=f.state,
                    condition=f.condition,
                    source=answer.source,
                )
                for f in found
                if f.falls_short
            )
        else:
            self.assertEqual(
                report.unchecked,
                f"{self.pdk.name} answers it unchecked: {answer.unchecked.reason}",
            )
            self.assertEqual(list(report.wells), [])
        self.assertEqual(
            problems("high_voltage_wells", answer, reports_pb2.DrcReport(), signoff),
            [],
        )

    def _poly(self, hazard: str) -> None:
        """A poly check, as the PDK answers its hazard, with Ledare's
        estimates of what it leaves out: by its figures, which the
        fixture's run of poly, at its least width, the one link between two
        pieces of its net's metal, falls short of at its DC state, its drop
        far above any critical one, with poly meshed at the sign-off file's
        resistance; or as unchecked. The report is the one that the check's
        program writes of the suite's fixture, its NMOS's 2 mA into the
        run's diffusion, of its cells, as its action writes it
        (conformance_fixtures.py), each figure held to what the fixture
        gives by hand."""
        answer = getattr(self.answers, hazard)
        signoff = begun(hazard, self.pdk.name, self.answers)
        report = poly_currents_report_pb2.PolyCurrentsReport.FromString(
            _fixture_file(f"poly_{self.pdk.name}.{hazard}_report.binpb")
        )
        if answer.WhichOneof("answer") == "limits":
            self.assertEqual(report.error, "")
            tech = Tech(self.pdk)
            sheets = [
                value_in(getattr(self.answers.poly_resistance, corner), "ohm")
                for corner in ("typical", "high", "low")
            ]
            self.assertEqual(
                [report.poly_typical_ohms, report.poly_high_ohms, report.poly_low_ohms],
                sheets,
            )
            field = poly_currents.FIGURES[hazard]
            given = getattr(answer.limits.figure, field)
            figure = (
                value_in(given, poly_currents.UNITS[field])
                if field in poly_currents.UNITS
                else given
            )
            held = answer.limits.drop
            drop = value_in(held.drop, "mV") if held.HasField("drop") else 0.0
            least = tech.layer("poly").min_width_nm / 1000
            self.assertEqual([net.item for net in report.nets], ["a"])
            (net,) = report.nets
            # The run, at its least width, carries all of the fixture's 2 mA,
            # at its DC state, the worst of the net's.
            run = net.runs[0]
            self.assertAlmostEqual(run.ma, 2.0, delta=1e-6)
            self.assertAlmostEqual(run.narrowest_um, least)
            self.assertAlmostEqual(run.width_um, least)
            self.assertAlmostEqual(run.ma_per_um, 2.0 / least, delta=1e-6 / least)
            condition = Condition(pdk=self.pdk, temperature_c=90.0).describe()
            self.assertEqual((run.state, run.condition), ("on", condition))
            # Its 40 squares at the sheet's high resistance, 2 mA across
            # them, by hand, which the mesh's cells' centres put a little
            # lower.
            by_hand = 40 * sheets[1] * 2.0
            self.assertEqual(run.drop_resistances, "high")
            self.assertTrue(0.9 * by_hand < run.drop_mv <= by_hand, run.drop_mv)
            if hazard == poly_currents.CURRENTS:
                self.assertAlmostEqual(net.limit, figure)
                self.assertAlmostEqual(net.ratio, 2.0 / least / figure, places=6)
            else:
                self.assertAlmostEqual(net.limit, figure * least)
                self.assertAlmostEqual(net.ratio, figure)
                self.assertTrue(run.critical)
                self.assertGreaterEqual(run.drop_mv, drop)
            self.assertTrue(net.over)
            signoff.findings.extend(
                report_pb2.SignoffFinding(
                    hazard=hazard,
                    item=net.item,
                    value=net.runs[0].ma_per_um,
                    limit=net.limit,
                    ratio=net.ratio,
                    unit="mA/um",
                    state=net.runs[0].state,
                    condition=net.runs[0].condition,
                    source=answer.source,
                    guideline=answer.guideline,
                )
                for net in report.nets
                if net.over
            )
        else:
            self.assertNotEqual(report.unchecked, "")
            self.assertEqual(list(report.nets), [])
        self.assertEqual(problems(hazard, answer, reports_pb2.DrcReport(), signoff), [])

    def test_the_poly_current_check_finds_its_fixture(self) -> None:
        self._listed("poly_currents")
        self._poly(poly_currents.CURRENTS)

    def test_the_narrow_poly_check_finds_its_fixture(self) -> None:
        """Its figures are Ledare's estimates on every PDK, which the
        fixture's run, at the least width, is narrower than and drops far
        more than."""
        self._listed("narrow_poly")
        self._poly(poly_currents.NARROW)


if __name__ == "__main__":
    PDK = sys.argv[1]
    given = [arg for arg in sys.argv[2:] if arg.startswith("--list=")]
    if len(given) != 1:
        raise SystemExit("conformance_test.py <pdk> --list=<rlocation>")
    LISTED = _listed_keys(given[0].removeprefix("--list="))
    sys.argv[1:] = [arg for arg in sys.argv[2:] if not arg.startswith("--list=")]
    unittest.main()
