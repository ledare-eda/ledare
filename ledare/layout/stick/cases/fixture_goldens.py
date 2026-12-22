# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's cases on Stick: each of the pictures' fixture families as stick
diagrams, drawn in a test's process as a tool draws a block's diagram
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), through the same golden
format (proposals/done/stick_blocks.md, "The fixtures that replace the
pictures'").

A case is a diagram of this package, the schematic generator that its
picture's `*_cases.py` had, moved here, or the schematic that its
picture's case read from ledare/layout, as a generator here
(dummy_switches.py), and its parameters, a
`CaseParameters` (cases.proto), on the PDKs that its picture's case draws
on (`Fixture.pdks`), which no test draws it beside. The library keeps the
pictures' fixture_goldens.py's interface, `FAMILIES`, `PDKS`,
`fixtures(family)`, `Fixture.drawn(pdk)` and `Fixture.entry(pdk)`, so that
the tests of the lowering's invariants read either set alike; a case is
drawn by the drawing program, as the build's actions draw.

A test gets the diagrams, their descriptor set, Stick's programs and the
drawing program by its arguments, as //framework_tests/private:derived_gaps_test
gets a block's diagram, each file by its rlocation path (`ARGUMENTS`,
`configured`): its BUILD gives them as the package's `_STICK_ARGS` and
`_STICK_DATA` do, the drawing program a test-only data dependency, which
links nothing of draw/'s (proposals/done/layout_in_rust.md, "Its rules", 4)."""

from __future__ import annotations

import argparse
import dataclasses
import re
import subprocess
import tempfile
from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass, field
from functools import partial
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import block_golden
from ledare.layout.drawers import diagram_drawer
from ledare.layout.drawers.diagram_edits import TestEdits, drawn_with_test_edits
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.routing.renaming import fingerprints as reversed_fingerprints
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import (
    capacitors,
    crossings,
    diodes,
    dummies,
    dummy_switches,
    frames,
    landings,
    resistors,
    rings,
    uncontacted,
    untaken,
    widths,
)
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block, Generator
from third_party.python.shard import Shard

# The families that have cases on Stick so far, in the pictures' order;
# each MR of step 7d adds one.
FAMILIES = (
    "capacitors",
    "crossings",
    "diodes",
    "dummies",
    "dummy_switches",
    "frames",
    "landings",
    "resistors",
    "rings",
    "widths",
)
PDKS = ("gf180mcuD", "sky130A")

# The package, which the cases' labels name.
PACKAGE = "//ledare/layout/stick/cases"


@dataclass
class _Files:
    """What a test's arguments give: each diagram by its file's name, the
    descriptor set of cases.proto, and Stick's programs, the drawing
    steps' and the front end's check of a diagram's variants
    (`stick_check`)."""

    diagrams: dict[str, Path] = field(default_factory=dict)
    descriptors: Path | None = None
    programs: diagram.Programs | None = None
    check: Path | None = None


_FILES = _Files()

# The arguments that `configured` reads, each an rlocation path.
ARGUMENTS = (
    "--diagram",
    "--descriptors",
    "--stick-declarations",
    "--stick-expand",
    "--stick-check",
    "--pdk-descriptors",
)


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def written(name: str, text: str, directory: Path) -> str:
    """`text`, a copy of a case's diagram that a test changes, written in
    `directory` as `name` and drawn as a case's diagram of that name, as
    `configured` takes the cases' own: the name, which a variant of the case
    names."""
    path = directory / name
    path.write_text(text)
    _FILES.diagrams[name] = path
    return name


# Where Stick's programs and the cases' descriptor set stand in the runfiles
# of a test that `configured` didn't give them, as case_drawing's data.
_STICK = own_path("ledare/layout/stick")
_FROM_RUNFILES = {
    "descriptors": own_path("ledare/layout/stick/cases/cases_descriptors.binpb"),
    "declarations": f"{_STICK}/expansion/stick_declarations",
    "expand": f"{_STICK}/expansion/stick_expand",
    "pdk_descriptors": f"{_STICK}/frontend/pdk_descriptors.binpb",
    # The drawing program, where a test carries it (cases.bzl, and this
    # package's `_STICK_DATA`, as a test-only data dependency).
    "draw": own_path("ledare/layout/draw/draw"),
}


def _unconfigured() -> None:
    """For a test that draws a diagram's text and no case's file, and so
    isn't given the cases' files by its arguments (`configured`), as a test
    that places a case module's rows: Stick's programs and the cases'
    descriptor set from the runfiles, where case_drawing's data puts them.
    Nothing where `configured` gave them already."""
    if _FILES.programs is not None and _FILES.descriptors is not None:
        return
    _FILES.descriptors = _runfile(_FROM_RUNFILES["descriptors"])
    _FILES.programs = diagram.Programs(
        _runfile(_FROM_RUNFILES["declarations"]),
        _runfile(_FROM_RUNFILES["expand"]),
        _runfile(_FROM_RUNFILES["pdk_descriptors"]),
        _found(_FROM_RUNFILES["draw"]),
    )


def _found(rlocation: str) -> Path | None:
    """The file at `rlocation` in the runfiles, None where they lack it."""
    try:
        return _runfile(rlocation)
    except FileNotFoundError:
        return None


def stick(name: str, label: str, path: Path | None = None) -> diagram.Diagram:
    """The diagram `name` among the test's arguments (`configured`), or the
    one at `path`, as `DiagramLayout` reads it, typed by the test's
    descriptor set, its errors naming `label`; for a diagram at `path`, the
    descriptor set from the runfiles where the test's arguments didn't give
    it (`_unconfigured`)."""
    if _FILES.descriptors is None and path is not None:
        _unconfigured()
    if _FILES.descriptors is None:
        raise RuntimeError(f"{name}: fixture_goldens.configured first")
    found = path or _FILES.diagrams.get(name)
    if found is None:
        raise RuntimeError(
            f"{name} is not among the test's arguments (fixture_goldens.configured)"
        )
    return diagram.Diagram(found, _FILES.descriptors, PDKS, label)


def programs() -> diagram.Programs:
    """Stick's programs, as the test's arguments give them (`configured`),
    or from the runfiles where they didn't (`_unconfigured`), the drawing
    program among them where the test carries it (cases.bzl)."""
    _unconfigured()
    assert _FILES.programs is not None
    return _FILES.programs


def diagram_text(name: str) -> str:
    """The text of the case's diagram `name`, as `configured` reads it."""
    found = _FILES.diagrams.get(name)
    if found is None:
        raise RuntimeError(f"{name} is not among the test's arguments")
    return found.read_text()


def configured(argv: Sequence[str]) -> list[str]:
    """The cases' files read from `argv`'s `ARGUMENTS`, `--diagram` once a
    diagram, each an rlocation path; the rest of `argv` given back, for the
    test's own parser."""
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--diagram", action="append", default=[])
    for flag in ARGUMENTS[1:]:
        parser.add_argument(flag, required=True)
    # The drawing program, which a test is given (cases.bzl, and this
    # package's `_STICK_ARGS`), as a test-only data dependency; none for a
    # test that draws no case.
    parser.add_argument("--draw")
    args, rest = parser.parse_known_args(argv)
    for rlocation in args.diagram:
        path = _runfile(rlocation)
        _FILES.diagrams[path.name] = path
    _FILES.descriptors = _runfile(args.descriptors)
    _FILES.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw) if args.draw else None,
    )
    _FILES.check = _runfile(args.stick_check)
    return rest


# An entry of what `stick_check` lists, a diagnostic at its place.
_ENTRY = re.compile(r"(?m)^(?=\S+\.stk:\d+:\d+: )")


def listed_points(printed: str) -> str:
    """The points without an image in `printed`, what `stick_check` prints of
    a diagram that passes, each entry as it prints it: those of its listing
    (`_UNPAIRED`, which a line of the variants that pass follows) but the
    free ends that no statement places, which have an image, an end that
    their statements pair with them; empty where it lists none. A
    RuntimeError where it prints entries under no listing that this reads,
    as where the listing's heading changes, so that a missing image is never
    read as none."""
    _, listed, rest = printed.partition(_UNPAIRED)
    if not listed:
        if _ENTRY.search(printed):
            raise RuntimeError(
                f"stick_check printed entries under no listing that this reads:\n{printed}"
            )
        return ""
    entries = _ENTRY.split(rest.rsplit("\n", 2)[0])
    return "".join(
        e for e in entries if " is placed by no symmetry statement: " not in e
    )


# What `stick_check` prints before the points that the symmetry statements
# give no image, which a line of the variants that pass follows.
_UNPAIRED = "What the symmetry statements list: the points that none gives an image and the free ends that none places:\n"


@dataclass(frozen=True)
class Steps:
    """A case's first three steps on a PDK, as a drawer runs them
    (drawers/diagram_drawer.py, `drawn_by_program`): its rows'
    declarations, the statements that they draw by, and the expansion on
    the rows that they placed."""

    declared: Declarations
    statements: Statements
    expanded: expansion_pb2.Expanded


@dataclass(frozen=True)
class Fixture:
    """One case: its name, its diagram's file, its schematic and its
    parameters, on the PDKs that its picture's case draws on, at the tests'
    tap distance (`fixture_pdk`) where its picture's is; and where its
    parameters follow from its PDK's figures, as a width's from its wide
    metal, what fills them in on each (`tuned`, `on`)."""

    name: str
    diagram: str
    schematic: Generator[CaseParameters]
    parameters: CaseParameters
    pdks: tuple[str, ...] = PDKS
    at_fixture_tap_distance: bool = False
    tuned: Callable[[CaseParameters, Tech], CaseParameters] | None = None

    def on(self, pdk_name: str) -> CaseParameters:
        """The case's parameters on ``pdk_name``: `parameters`, as `tuned`
        fills them in from the PDK's figures where it does."""
        if self.tuned is None:
            return self.parameters
        return self.tuned(self.parameters, Tech(self.pdk(pdk_name)))

    def pdk(self, pdk_name: str) -> pdk_lib.Pdk:
        """`pdk_name` as the case draws on it: a ValueError where its
        picture's case draws on no such PDK."""
        if pdk_name not in self.pdks:
            raise ValueError(f"{self.name} draws on {', '.join(self.pdks)} alone")
        if self.at_fixture_tap_distance:
            return fixture_pdk(pdk_name)
        return pdk_testing.load(pdk_name)

    def block(self, pdk_name: str) -> Block:
        """The case's schematic on `pdk_name`."""
        return self.schematic(self.on(pdk_name), self.pdk(pdk_name))

    def label(self) -> str:
        """The label that its errors name."""
        return f"{PACKAGE}:{self.diagram.removesuffix('.stk')}"

    def with_diagram(self, diagram: str) -> Fixture:
        """This case with another diagram, ``diagram``, of its schematic,
        parameters and PDKs."""
        return dataclasses.replace(
            self, name=f"{self.name} ({diagram})", diagram=diagram
        )

    def stick(self) -> diagram.Diagram:
        """Its diagram, as `DiagramLayout` reads it."""
        name = self.diagram
        found = _FILES.diagrams.get(name)
        if found is None or _FILES.descriptors is None:
            raise RuntimeError(
                f"{name} is not among the test's arguments (fixture_goldens.configured)"
            )
        return diagram.Diagram(found, _FILES.descriptors, self.pdks, self.label())

    def layout(self) -> diagram_drawer.DiagramLayout:
        """The case's layout, drawn on a PDK as a tool draws a block's
        diagram."""
        assert _FILES.programs is not None, "fixture_goldens.configured first"
        return diagram_drawer.DiagramLayout(
            self.schematic, self.stick(), _FILES.programs
        )

    def entry(self, pdk_name: str) -> block_golden.Entry:
        """The case's golden entry on ``pdk_name``: the Drawing that the
        drawing program wrote of it (`DrawnLayout.drawing`)."""
        return block_golden.drawn(
            f"{pdk_name} {self.name}", self.drawn(pdk_name).drawing
        )

    def drawn(self, pdk_name: str) -> diagram_drawer.DrawnLayout:
        """The case drawn on ``pdk_name`` by the build's steps, the drawing
        program's drawing among them, and read back from what it wrote
        (`DiagramLayout.drawn`): the cell, the rows that it drew on, and
        what its lowering drew and chose (`DrawnLayout.lowered`). A test
        that draws it again with its rows' gaps pinned or its choices
        stated edits the program's data between the steps
        (drawers/diagram_edits.py, `drawn_with_test_edits`, on `layout()`)."""
        pdk = self.pdk(pdk_name)
        return self.layout().drawn(self.on(pdk_name), pdk)

    def edited(
        self,
        pdk_name: str,
        edits: TestEdits,
        on: pdk_lib.Pdk | None = None,
        limits: Limits | None = None,
    ) -> diagram_drawer.DrawnLayout:
        """The case drawn on ``pdk_name`` as `drawn` draws it, with ``edits``
        of the program's data between the steps: its rows' gaps pinned in
        their declarations, or statements before its `Expanded`'s
        (drawers/diagram_edits.py); on ``on``, a PDK of that name with a rule
        changed, where given, and its lowering at ``limits``, a tool's,
        where given."""
        pdk = on or self.pdk(pdk_name)
        return drawn_with_test_edits(
            self.layout(), self.on(pdk_name), pdk, edits, limits=limits
        )

    def placed(
        self,
        pdk_name: str,
        placing: Callable[[Declarations], None] | None = None,
        on: pdk_lib.Pdk | None = None,
    ) -> placement_pb2.Placed:
        """The case's rows on ``pdk_name`` as the build's rows step first
        places them (`diagram_drawer.placed_rows`), with ``placing`` applied to their
        declarations where given, on ``on`` where given."""
        pdk = on or self.pdk(pdk_name)
        programs = _FILES.programs
        assert programs is not None, "fixture_goldens.configured first"
        stick = self.stick()
        parameters = self.on(pdk_name)
        block = self.schematic(parameters, pdk)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(
                block, pdk, parameters, work, self.schematic.name
            )
            declared, statements = (
                work / "declarations.binpb",
                work / "statements.binpb",
            )
            diagram.declarations(programs, stick, variant, declared, statements)
            if placing is not None:
                found = Declarations.FromString(declared.read_bytes())
                placing(found)
                declared.write_bytes(found.SerializeToString())
            return diagram_drawer.placed_rows(
                stick, variant, declared, statements, work / "rows.binpb", None
            )

    def steps(self, pdk_name: str) -> Steps:
        """The case's first three steps on ``pdk_name``, as the drawing
        step is given them: its declarations, its rows placed by the build's
        rows step (`diagram_drawer.placed_rows`), and its expansion on them."""
        pdk = self.pdk(pdk_name)
        programs = _FILES.programs
        assert programs is not None, "fixture_goldens.configured first"
        stick = self.stick()
        parameters = self.on(pdk_name)
        block = self.schematic(parameters, pdk)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(
                block, pdk, parameters, work, self.schematic.name
            )
            declared, statements = (
                work / "declarations.binpb",
                work / "statements.binpb",
            )
            diagram.declarations(programs, stick, variant, declared, statements)
            found = Steps(
                Declarations.FromString(declared.read_bytes()),
                Statements.FromString(statements.read_bytes()),
                expansion_pb2.Expanded(),
            )
            rows = work / "rows.binpb"
            diagram_drawer.placed_rows(stick, variant, declared, statements, rows, None)
            output = work / "expanded.binpb"
            diagram.expand(programs, stick, variant, rows, output)
            expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
        return dataclasses.replace(found, expanded=expanded)

    def unpaired(self, pdk_name: str) -> str:
        """The points that the case's symmetry statements give no image on
        ``pdk_name``, as `stick_check` lists them, each at its place in
        the diagram, which it lists and doesn't refuse
        (stick_format.md, "The symmetry statements and their listed
        points"): empty where there are none, as a picture's
        `Expansion.asymmetric` is. A free end that no statement places,
        which `stick_check` lists too, has an image, an end that its
        statements pair with it end to end, and is left out
        (stick_format.md, "Free ends"). A RuntimeError where the check
        fails."""
        pdk = self.pdk(pdk_name)
        programs, check = _FILES.programs, _FILES.check
        assert programs is not None and check is not None, (
            "fixture_goldens.configured first"
        )
        stick = self.stick()
        parameters = self.on(pdk_name)
        block = self.schematic(parameters, pdk)
        with tempfile.TemporaryDirectory() as directory:
            variant = diagram.variant_files(
                block, pdk, parameters, Path(directory), self.schematic.name
            )
            ran = subprocess.run(
                [
                    str(check),
                    f"--diagram={stick.path}",
                    f"--descriptors={stick.descriptors}",
                    f"--message={variant.message}",
                    f"--pdks={','.join(stick.pdks)}",
                    f"--pdk-descriptors={programs.pdk_descriptors}",
                    variant.flag,
                ],
                capture_output=True,
                text=True,
                check=False,
            )
        if ran.returncode:
            raise RuntimeError(f"stick_check on {stick.name}: {ran.stdout}{ran.stderr}")
        return listed_points(ran.stdout)

    def fingerprints(self, pdk_name: str) -> tuple[str, str]:
        """The fingerprints of the case drawn on ``pdk_name`` by the drawing
        program: with its graph's names, and with every routing name's order
        reversed through the shared lowering stand-in
        (`renaming.fingerprints`), holding that every intercepted request was
        renamed and that both runs found the same stated vias."""
        pdk = self.pdk(pdk_name)
        parameters = self.on(pdk_name)
        layout = self.layout()
        draw_bin = layout.programs.draw
        if draw_bin is None:
            raise RuntimeError(f"{self.name}: has no drawing program")

        def run(wrapped: Path) -> str:
            replaced = dataclasses.replace(
                layout,
                programs=dataclasses.replace(layout.programs, draw=wrapped),
            )
            return replaced.drawn(parameters, pdk).cell.fingerprint()

        return reversed_fingerprints(run, draw_bin=draw_bin)


# The capacitors' `guarded`, apart from `fixtures`, as the pictures' GUARDED
# is apart from their CASES: its check test alone draws it. Its subject is
# GF180MCU's DCF.11b, and its 85 um capacitor breaks SKY130's capm.12, so it
# draws on gf180mcuD alone, as its picture's does.
GUARDED = Fixture(
    "guarded",
    "capacitors_guarded.stk",
    capacitors.guarded_input,
    CaseParameters(),
    ("gf180mcuD",),
)


# The untaken contacts' cases (untaken.py), apart from `fixtures`, as
# GUARDED is: their check test alone draws them, at the narrowest width that
# holds a contact on each PDK, their row's sources and drains down and up.
UNTAKEN = (
    Fixture(
        "series",
        "untaken_series.stk",
        untaken.untaken_series,
        CaseParameters(),
        tuned=untaken.tuned,
    ),
    Fixture(
        "series_up",
        "untaken_series_up.stk",
        untaken.untaken_series,
        CaseParameters(),
        tuned=untaken.tuned,
    ),
)


# The untaken contacts' mirrored pairs (untaken.py): both drains open, and
# one taken by a wire, the other open; drawn by the check test alone, as
# `UNTAKEN`.
UNTAKEN_PAIRS = (
    Fixture(
        "mirrored",
        "untaken_mirrored.stk",
        untaken.untaken_pair,
        CaseParameters(),
        tuned=untaken.tuned,
    ),
    Fixture(
        "one_side",
        "untaken_one_side.stk",
        untaken.untaken_one_side,
        CaseParameters(),
        tuned=untaken.tuned,
    ),
)


# The untaken contacts' rows of other kinds (untaken.py): x across a step of
# two widths, two open drains across a break, and the series pair with taps
# butted against its ends; drawn by the check test alone, as `UNTAKEN`.
UNTAKEN_KINDS = (
    Fixture(
        "step",
        "untaken_step.stk",
        untaken.untaken_step,
        CaseParameters(),
        tuned=untaken.tuned,
    ),
    Fixture(
        "break",
        "untaken_break.stk",
        untaken.untaken_break,
        CaseParameters(),
        tuned=untaken.tuned,
    ),
    Fixture(
        "butted",
        "untaken_butted.stk",
        untaken.untaken_series,
        CaseParameters(),
        tuned=untaken.tuned_butted,
    ),
)


@dataclass(frozen=True)
class WithoutContacts:
    """A case whose row the rows' rule draws with shared regions without a
    contact, as nothing but its two transistors joins their nets (step 4 of
    proposals/done/uncontacted_stacks.md): the case, the joins between the row's
    groups that its cell records (`TransistorRow.uncontacted`), each by the
    left one's index, and the row's string, `pattern`, which `marked` writes
    with a `.` on each of those regions, the same case drawn with every
    region contacted."""

    case: Fixture
    joins: tuple[int, ...]
    pattern: str
    marked: str

    def drawn(self, pdk_name: str) -> diagram_drawer.DrawnLayout:
        """The case drawn on ``pdk_name``, its regions without a contact."""
        return self.case.drawn(pdk_name)

    def contacted(self, pdk_name: str) -> diagram_drawer.DrawnLayout:
        """The case drawn on ``pdk_name`` with its row's string `marked`, a
        `.` on each of its regions, which keeps each region's contact: its
        diagram's text so changed, written apart (`written`)."""
        source = _FILES.diagrams.get(self.case.diagram)
        if source is None:
            raise RuntimeError(f"{self.case.diagram}: fixture_goldens.configured first")
        text = source.read_text()
        quoted = f'"{self.pattern}"'
        if text.count(quoted) != 1:
            raise RuntimeError(
                f"{self.case.diagram} writes {quoted} once, not as given"
            )
        name = written(
            f"{self.case.name}_marked.stk",
            text.replace(quoted, f'"{self.marked}"'),
            Path(tempfile.mkdtemp()),
        )
        return self.case.with_diagram(name).drawn(pdk_name)


def _without_contacts(
    name: str,
    diagram: str,
    schematic: Generator[CaseParameters],
    joins: tuple[int, ...],
    pattern: tuple[str, str],
) -> tuple[WithoutContacts, WithoutContacts]:
    """The case `name` of `schematic` on `diagram`, its row's `joins` drawn
    without a contact, at the least length, and as `<name>_longer` at twice
    it, each of the narrowest fingers that hold a contact; `pattern` its row's
    string and the same marked."""
    return (
        WithoutContacts(
            Fixture(name, diagram, schematic, CaseParameters(), tuned=untaken.tuned),
            joins,
            *pattern,
        ),
        WithoutContacts(
            Fixture(
                f"{name}_longer",
                diagram,
                schematic,
                CaseParameters(),
                tuned=uncontacted.longer,
            ),
            joins,
            *pattern,
        ),
    )


# The regions drawn without a contact (uncontacted.py): a series pair, a
# chain of three on three gate nets and a mirrored pair of stacks, each at
# the least length and at twice it; drawn by their check test alone, as
# `UNTAKEN`. The matched pair, which the rows keep contacted (rule 8), the
# check test draws apart. untaken_series.stk is the series pair's diagram with
# its region marked `.`, which `UNTAKEN`'s tests draw contacted.
UNCONTACTED = (
    *_without_contacts(
        "series",
        "uncontacted_series.stk",
        uncontacted.series,
        (0,),
        ("MNA MNB", "MNA . MNB"),
    ),
    *_without_contacts(
        "chain",
        "uncontacted_chain.stk",
        uncontacted.chain,
        (0, 1),
        ("MNA MNB MNC", "MNA . MNB . MNC"),
    ),
    *_without_contacts(
        "mirrored",
        "uncontacted_mirrored.stk",
        uncontacted.mirrored,
        (0,),
        ("MCL MIL | MIR MCR", "MCL . MIL | MIR . MCR"),
    ),
)

# Two identical series stacks side by side, `MNA0 MNB0 MNB1 MNA1`, their
# inner nodes xa and xb drawn without a contact, at the least length:
# connectivity alone can't tell the two nodes apart, which the names after
# extraction do (step 3 of proposals/done/uncontacted_stacks.md); two stacks
# side by side written per finger, as the proposal's "Folded devices" writes
# them; drawn by its names' test and the rule's.
UNCONTACTED_STACKS = WithoutContacts(
    Fixture(
        "stacks",
        "uncontacted_stacks.stk",
        uncontacted.stacks,
        CaseParameters(),
        tuned=untaken.tuned,
    ),
    (0, 2),
    "MNA0 MNB0 MNB1 MNA1",
    "MNA0 . MNB0 MNB1 . MNA1",
)

# `series` of PMOS in an n-well (uncontacted.py's `pmos_series`), x drawn
# without a contact, of the narrowest PMOS fingers that hold a contact and
# of fingers 2 um wide, at the least length: Magic reads PMOS diffusion by
# rules of its own, so its node's name is held apart; drawn by its names'
# test alone.
UNCONTACTED_PMOS = tuple(
    WithoutContacts(
        Fixture(
            name,
            "uncontacted_pmos.stk",
            uncontacted.pmos_series,
            CaseParameters(width=width),
            tuned=uncontacted.pmos_tuned,
        ),
        (0,),
        "MPA MPB",
        "MPA . MPB",
    )
    for name, width in (("pmos_series", 0), ("pmos_series_wide", 2000))
)


def case(family: str, name: str) -> Fixture:
    """The case ``name`` of ``family``."""
    (found,) = (f for f in fixtures(family) if f.name == name)
    return found


def fixtures(family: str) -> Iterator[Fixture]:
    """Every case in a family, in its picture's order."""
    if family == "capacitors":
        yield Fixture(
            "over", "capacitors_over.stk", capacitors.capacitor_over, CaseParameters()
        )
        yield Fixture(
            "among",
            "capacitors_among.stk",
            capacitors.capacitor_among,
            CaseParameters(),
        )
    elif family == "crossings":
        yield Fixture("latch", "crossings_latch.stk", crossings.LATCH, CaseParameters())
        # Three of the four at the tests' tap distance, as their pictures.
        yield Fixture(
            "latch_below_resets",
            "crossings_latch_below_resets.stk",
            crossings.LATCH_BELOW_RESETS,
            CaseParameters(),
            at_fixture_tap_distance=True,
        )
        yield Fixture(
            "quad",
            "crossings_quad.stk",
            crossings.QUAD,
            CaseParameters(),
            at_fixture_tap_distance=True,
        )
        yield Fixture(
            "two_quads",
            "crossings_two_quads.stk",
            crossings.TWO_QUADS,
            CaseParameters(),
            at_fixture_tap_distance=True,
        )
        # Ledare's own, which no picture had: the quad with heads stated to
        # keep one cut (`head_cuts`), the load's joined across the axis and
        # a pair of the lower quad's, each the other's image under the
        # frame's mirror_x.
        yield Fixture(
            "quad_heads",
            "crossings_quad_heads.stk",
            crossings.QUAD,
            CaseParameters(),
            at_fixture_tap_distance=True,
        )
    elif family == "diodes":
        # Ledare's own, which no picture had: rows of a diode.
        for name, schematic in (
            ("alone", diodes.diode_alone),
            ("both", diodes.diodes_both),
            ("among", diodes.diode_among),
        ):
            yield Fixture(name, f"diodes_{name}.stk", schematic, CaseParameters())
    elif family == "dummies":
        yield Fixture(
            "two", "dummies_two.stk", dummies.dummies_two, CaseParameters(dummies=2)
        )
        yield Fixture(
            "one_finger",
            "dummies_one_finger.stk",
            dummies.dummies_one_finger,
            CaseParameters(dummies=1),
        )
        yield Fixture(
            "butted",
            "dummies_two.stk",
            dummies.dummies_two,
            CaseParameters(dummies=0, butted=True),
        )
    elif family == "dummy_switches":
        yield Fixture(
            "switch",
            "dummy_switches.stk",
            dummy_switches.dummy_switch,
            CaseParameters(),
        )
        yield Fixture(
            "stepped",
            "dummy_switches.stk",
            dummy_switches.dummy_switch,
            CaseParameters(stepped=True),
        )
        # Ledare's own, which no picture had: the dummy's head stated to
        # keep one cut (`head_cuts`), the switch's two.
        yield Fixture(
            "heads",
            "dummy_switches_heads.stk",
            dummy_switches.dummy_switch,
            CaseParameters(),
        )
    elif family == "frames":
        # The pictures' names: the gaps between the frames that each draws
        # at, the lowering's (`auto`), stated least, or pinned.
        for name, diagram_name, schematic, p in (
            ("top gaps=auto", "top", frames.TWO_STAGES, CaseParameters()),
            (
                "bottom gaps=at_least_2500_1000",
                "bottom",
                frames.TWO_STAGES,
                CaseParameters(),
            ),
            ("wide gaps=auto", "top", frames.WIDE_RESISTOR, CaseParameters()),
            ("level gaps=auto", "level", frames.TWO_STAGES, CaseParameters()),
            (
                "top gaps=2000_2500",
                "top",
                frames.TWO_STAGES,
                CaseParameters(pinned=True),
            ),
            (
                "bottom gaps=2000_2500",
                "bottom",
                frames.TWO_STAGES,
                CaseParameters(pinned=True),
            ),
            ("mirrored gaps=auto", "mirrored", frames.TWO_PAIRS, CaseParameters()),
        ):
            yield Fixture(name, f"frames_{diagram_name}.stk", schematic, p)
    elif family == "landings":
        for name, schematic in (
            ("between", landings.landing_tail),
            ("over", landings.landing_over),
            ("near", landings.landing_near),
            ("beyond", landings.landing_tail),
            ("track", landings.landing_track),
            ("strap_over", landings.landing_over),
            ("run_on", landings.landing_run_on),
            ("diode_tracks", landings.landing_diodes),
            ("diode_strap", landings.landing_diodes),
        ):
            yield Fixture(name, f"landings_{name}.stk", schematic, CaseParameters())
    elif family == "resistors":
        for name, schematic in (
            ("pair", resistors.resistor_pair),
            ("chain", resistors.resistor_chain),
            ("between", resistors.resistors_between),
        ):
            yield Fixture(name, f"resistors_{name}.stk", schematic, CaseParameters())
    elif family == "rings":
        # Each ring's case on its picture's PDKs: the marked rings on sky130A
        # alone, which gives no second ring's figures, and nmos_double on
        # gf180mcuD alone, as sky130A's deck allows no hole in an n-well.
        for name, schematic, diagram_name, p, pdks in (
            ("nmos", rings.ring_nmos, "nmos", CaseParameters(), PDKS),
            ("pmos", rings.ring_pmos, "pmos", CaseParameters(), PDKS),
            (
                "nmos_butted",
                rings.ring_nmos,
                "nmos",
                CaseParameters(butted=True),
                PDKS,
            ),
            (
                "pmos_butted",
                rings.ring_pmos,
                "pmos",
                CaseParameters(butted=True),
                PDKS,
            ),
            ("nmos_side", rings.ring_nmos, "nmos_side", CaseParameters(), PDKS),
            ("pmos_side", rings.ring_pmos, "pmos_side", CaseParameters(), PDKS),
            (
                "nmos_marked",
                rings.ring_nmos,
                "nmos",
                CaseParameters(marked=True),
                ("sky130A",),
            ),
            (
                "pmos_marked",
                rings.ring_pmos,
                "pmos",
                CaseParameters(marked=True),
                ("sky130A",),
            ),
            (
                "nmos_double",
                rings.ring_nmos,
                "nmos_double",
                CaseParameters(second_ring=True),
                ("gf180mcuD",),
            ),
            (
                "pmos_double",
                rings.ring_pmos,
                "pmos_double",
                CaseParameters(second_ring=True),
                PDKS,
            ),
        ):
            yield Fixture(name, f"rings_{diagram_name}.stk", schematic, p, pdks)
    elif family == "widths":
        for name, case in widths.CASES.items():
            yield Fixture(
                name,
                f"widths_{name}.stk",
                widths.width_switch,
                CaseParameters(fingers=case.fingers),
                at_fixture_tap_distance=True,
                tuned=case.tuned,
            )
    else:
        raise ValueError(f"unknown stick case family: {family}")


def entries(family: str, *, shard: Shard = Shard()) -> Iterator[block_golden.Entry]:
    """Select the shard before drawing, each case on its PDKs alone, in
    the pictures' entries' order."""
    pending = [
        partial(fixture.entry, pdk)
        for pdk in PDKS
        for fixture in fixtures(family)
        if pdk in fixture.pdks
    ]
    for entry in shard.select(pending):
        yield entry()
