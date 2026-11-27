"""The sign-off table of a block or a variant: for each of its processes, a
line per check that a foundry's sign-off asks of it, but those that the PDK
can't support in what it has, what checked the block and what came of it,
in words for a reader who doesn't know Ledare's checks
(proposals/done/signoff.md, "The sign-off table", decision 9); printed, or
written where `--output` says.

    bazel run //blocks/inverter:inverter_signoff_table
    bazel run //blocks/inverter:inverter_signoff_table -- --output=<path>

It is in no file of the source tree: `//ledare/tables:render` writes
every selected block's and variant's into a directory, as
`<name>_signoff.md` at its package (decisions/verification.md, "Ledare
renders every block's and variant's sign-off table, ...").

Its words are the reports' and the PDK's, never the block author's, but for
what the block lists and why:
- each check's report, which its action wrote, judged as the check's test
  judges it, by the tests' own verdicts (reading.py, answers_reading.py,
  signoff/matching/matching_reading.py,
  signoff/electromigration/report.py,
  signoff/voltages/voltages_reading.py,
  signoff/resistor_currents/resistor_currents_reading.py,
  signoff/high_voltage_wells/high_voltage_wells_reading.py,
  signoff/poly_currents/poly_currents_reading.py,
  signoff/hot_carriers/hot_carriers_reading.py,
  signoff/diode_bias/diode_bias_reading.py and the spec's
  reading.py), so that a line
  says what the test decides;
- the PDK's answers to its catalogue, its descriptor's and its sign-off
  file's (`signoff.load`): the sources of the figures that a check holds,
  and why what nothing checks is unchecked;
- what the block lists in its exceptions file, passed as extracted
  `CheckExceptions` (`--listed`) and `GuidelineDeclines`
  (`--listed-guidelines`) binaries, and why it declines or overrides an
  estimate of Ledare's, `declined_estimates` and `estimate_overrides`, from
  its LedareBlockInfo, which no report carries.

It is a binary, as the qualification table's is (decisions/specs.md, "A
block's qualification table is rendered from its reports, ..."), not an
action: what a block lists reaches the tests alone (decisions/
verification.md, "A check's action measures, and its test judges by what
the block lists"), and the table judges as they do. A ratio has two
significant figures, and the items at the worst one are each named, so
that a change that moves a figure by less leaves the table as it was, and
which of two mirror images a solver puts ahead doesn't reach it.

Usage:

    table --target=<label> [--output=<path>] @<arguments>

It prints the table, or writes it to `--output`, a path taken from the
directory that `bazel run` started in, as the qualification table's writer
does (ledare/spec/qualification.py). `--target` is the binary's label,
which the table's first line names. The file of arguments, which
`_signoff_table_arguments` in ledare/ledare.bzl writes, one a line:

    --block=<label>                the block's, as its checks name it
    --layout                       if it has a layout
    --spec                         if it has a spec
    --diagram                      if it, or a block that it places, draws
                                   from a stick diagram, whose single
                                   cuts' reasons its exceptions file gives
    --check=<check> ...            each valid check key (`CHECKS` in
                                   listing.bzl), against which `--listed`
                                   is validated
    --unfinishing=<check> ...      each check whose listed shortfall marks a
                                   block unfinished (`CHECKS` in listing.bzl)
    --unsimulated=<kind>|<why> ... what its spec checks leave out, as its
                                   `unsimulated` names it
    --declined-estimate=<estimate>|<why> ...
                                   Ledare's estimates that it declines
                                   (`declined_estimates`)
    --estimate-override=<pdk>|<estimate>|<why> ...
                                   its own figures in place of Ledare's
                                   estimates (`estimate_overrides`), whose
                                   values the reports give
    --process=<pdk>                each of its processes, in order, then:
    --report=<check>|<rlocation>   each report on the process: drc, lvs,
                                   signoff, matching, symmetry,
                                   electromigration, voltages,
                                   resistor_currents,
                                   preferred_resistor_currents,
                                   high_voltage_wells, poly_currents,
                                   narrow_poly, hot_carriers, diode_bias,
                                   spec (a line a shard), postlayout and
                                   circuit, the layout's, a binary Package
    --listed=<check>|<rlocation> ...
                                   its extracted `CheckExceptions` on the
                                   process
    --listed-guidelines=<rlocation> ...
                                   its extracted `GuidelineDeclines` on the
                                   process
"""

from __future__ import annotations

import math
import re
import sys
from collections.abc import Callable, Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import Any, TypeVar

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from drc import rules_pb2
from ledare import arguments, listing
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import (
    check_estimates,
    electromigration_estimates_listing,
    estimated_figure_pb2,
    estimates,
    estimates_pb2,
    hot_carriers_estimates_listing,
    matching_estimates_listing,
    narrow_poly_estimates_listing,
    pdk_pb2,
    poly_currents_estimates_listing,
    signoff_estimates_listing,
    signoff_pb2,
    voltages_estimates_listing,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.quantity.quantity import value_in
from ledare.signoff import (
    answers_reading,
    catalogue,
    pool_reading,
    reading,
    report_pb2,
    verification_pb2,
)
from ledare.signoff.diode_bias import diode_bias_reading, diode_bias_report_pb2
from ledare.signoff.drc import klayout_report
from ledare.signoff.electromigration import report as electromigration
from ledare.signoff.guidelines import guidelines
from ledare.signoff.high_voltage_wells import (
    high_voltage_wells_reading,
    high_voltage_wells_report_pb2,
)
from ledare.signoff.hot_carriers import hot_carriers_reading, hot_carriers_report_pb2
from ledare.signoff.matching import matching_reading
from ledare.signoff.matching.matching_rules import three_digits
from ledare.signoff.poly_currents import (
    poly_currents_reading,
    poly_currents_report_pb2,
)
from ledare.signoff.resistor_currents import (
    resistor_currents_reading,
    resistor_currents_report_pb2,
)
from ledare.signoff.symmetry import mirror_rules
from ledare.signoff.voltages import voltages_reading, voltages_report_pb2
from ledare.spec import holds_pb2, spec_report_pb2
from ledare.spec import reading as spec_reading
from ledare.spec.reports import summarize
from ledare.tables import table_file

# The keys of the checks that `known_violations` lists, which aren't
# hazards of the catalogue (`CHECKS` in ledare/listing.bzl).
_MATCHING = matching_reading.CHECK
_POSTLAYOUT = spec_reading.POSTLAYOUT

# Each kind of tool that runs a deck, for people.
_TOOLS = {
    pdk_pb2.DeckRules.MAGIC_DRC: "Magic's",
    pdk_pb2.DeckRules.KLAYOUT_DRC: "KLayout's",
    pdk_pb2.DeckRules.MAGIC_ANTENNA: "Magic's",
    pdk_pb2.DeckRules.OWN: "the DRC package's",
}

# What the table says first; it names what is the chip's
# (proposals/done/signoff.md, "What is the chip's"), which has no line.
_INTRO = (
    "What a foundry's sign-off asks of the block, on each of its processes, "
    "in separate Rules and Guidelines parts, a line per check: what came of "
    "it and what checked it, from the checks' "
    "reports and the PDK's answers to what sign-off checks, with what the "
    "block accepts, and why. A check is OK where it identified no issue; Not "
    "OK where a rule's check identified one, also one that the block accepts "
    "in its exceptions file; Not followed where a guideline's check identified "
    "one, including cuts its parameters state remain single and declined "
    "guidelines, with their reason and exact finding pin in its exceptions file; "
    "Unchecked "
    "where the block leaves it unchecked, as its "
    "exceptions file lists, or as it has no layout or no spec, and a guideline "
    "that only a limit of its spec can hold where the spec states none; and "
    "Unsupported "
    "where Ledare can't check it yet in what the block has, as "
    "docs/layout_coverage.md lists. The checks that the PDK can't "
    "support in what the block has aren't listed, nor what is the chip's: "
    "pads, ESD, I/O latch-up, the seal ring, fill and density, and die "
    "corners, which no block's check settles. A check of part of what its "
    "line names is rated on that part, but Unchecked where the block's "
    "BUILD.bazel leaves the rest out, as the spec's tests that it doesn't "
    "simulate. Each part's heading "
    "counts the block's three ratings, then, after a semicolon, the "
    "Unsupported lines, each where a line is of it. A ratio is the worst "
    "value's to the figure that holds it, to two significant figures, and "
    "names every item at it: the most that the value may be, or, where it "
    "says at least, the least, below 1 where it falls short."
)


@dataclass
class Process:
    """What the table reads of a process: each check's reports, by its key
    (`--report`), each by its path in the runfiles, and what the block lists
    there, its `--listed` and `--listed-guidelines` binaries."""

    pdk: str
    reports: dict[str, list[str]] = field(default_factory=dict)
    listed: list[str] = field(default_factory=list)
    listed_guidelines: list[str] = field(default_factory=list)


@dataclass
class Block:
    """What the table reads of a block or a variant (`--block`, `--layout`,
    `--spec`, `--diagram`, `--unfinishing`, `--unsimulated`,
    `--declined-estimate`, `--estimate-override`), and of each of its
    processes."""

    label: str = ""
    layout: bool = False
    spec: bool = False
    diagram: bool = False
    checks: set[str] = field(default_factory=set)
    unfinishing: set[str] = field(default_factory=set)
    unsimulated: list[str] = field(default_factory=list)
    declined: list[str] = field(default_factory=list)
    overridden: list[str] = field(default_factory=list)
    figures: list[str] = field(default_factory=list)
    transient_figures: list[str] = field(default_factory=list)
    processes: list[Process] = field(default_factory=list)


@dataclass
class Options:
    """How the program runs: as `target`, its binary, printing the table, or
    writing it to `output`."""

    target: str = ""
    output: str = ""


def parse(argv: Sequence[str]) -> tuple[Options, Block]:
    """The options and the block that `argv` give, its files of arguments
    read already (`arguments.expanded`). Raises ValueError for an argument
    that it doesn't take, and for a process's line before any process."""
    options = Options()
    block = Block()
    process: Process | None = None
    for argument in argv:
        name, _, value = argument.partition("=")
        if argument in ("--layout", "--spec", "--diagram"):
            setattr(block, name[2:], True)
        elif name in ("--target", "--output"):
            setattr(options, name[2:], value)
        elif name == "--block":
            block.label = value
        elif name == "--check":
            if not value:
                raise ValueError(f"{argument} names no check")
            block.checks.add(value)
        elif name == "--unfinishing":
            block.unfinishing.add(value)
        elif name == "--unsimulated":
            block.unsimulated.append(value)
        elif name == "--declined-estimate":
            block.declined.append(value)
        elif name == "--estimate-override":
            block.overridden.append(value)
        elif name == "--estimate-figure":
            block.figures.append(value)
        elif name == "--transient-figure":
            block.transient_figures.append(value)
        elif name == "--process":
            process = Process(value)
            block.processes.append(process)
        elif (
            name
            in (
                "--report",
                "--listed",
                "--listed-guidelines",
            )
            and process is None
        ):
            raise ValueError(f"{argument} names no process: give --process first")
        elif name == "--report" and process is not None:
            check, separator, path = value.partition("|")
            if not separator or not path:
                raise ValueError(f"{argument} isn't --report=<check>|<rlocation>")
            process.reports.setdefault(check, []).append(path)
        elif name == "--listed" and process is not None:
            process.listed.append(value)
        elif name == "--listed-guidelines" and process is not None:
            process.listed_guidelines.append(value)
        else:
            raise ValueError(f"{argument}: no such argument")
    for proc in block.processes:
        if proc.listed:
            if not block.checks:
                raise ValueError(
                    "--listed requires --check=<check> to declare valid check keys"
                )
            for item in proc.listed:
                check, separator, rlocation = item.partition("|")
                if not separator or not rlocation:
                    raise ValueError(f"--listed={item} isn't <check>|<rlocation>")
                if check not in block.checks:
                    raise ValueError(
                        f"--listed={item} names {check!r}, which isn't a known check: "
                        f"{', '.join(sorted(block.checks))}"
                    )
    return options, block


@dataclass(frozen=True)
class Listed:
    """What a block lists on a process: its entries and opt-outs read from
    extracted `CheckExceptions` binaries (`--listed`), the checks whose
    listed shortfall marks it unfinished, its `--unsimulated` lines, what its
    spec checks leave out, and why it declines or overrides each of Ledare's
    estimates there that it does, by the estimate's name (`--declined-estimate`
    and the process's `--estimate-override`)."""

    unfinishing: frozenset[str] = frozenset()
    unsimulated: Sequence[str] = ()
    estimates: Mapping[str, str] = field(default_factory=dict)
    # What the block takes of Ledare's estimates of a check's figures on the
    # process, with its own figures (`--estimate-figure`).
    taken: listing.Taken = field(default_factory=lambda: listing.Taken({}, {}, {}))
    # The block's own figures for its devices' transients on the process, by
    # class (`--transient-figure`).
    transient_figures: Mapping[str, listing.TransientFigure] = field(
        default_factory=dict
    )
    # Whether the block, or a block that it places, draws from a stick
    # diagram, which states its single cuts without a reason, as the
    # exceptions file gives them (`--diagram`).
    diagram: bool = False
    # Entries and opt-outs read from extracted `CheckExceptions` binaries
    # (`--listed`).
    listed_entries: Mapping[str, Mapping[str, listing.Entry]] = field(
        default_factory=dict
    )
    listed_unchecked: Mapping[str, str] = field(default_factory=dict)

    def entries(self, check: str) -> dict[str, listing.Entry]:
        """The block's entries of `check`, by item."""
        return dict(self.listed_entries.get(check, {}))

    def left_out(self) -> dict[str, str]:
        """What the block's spec checks leave out, by kind, with why."""
        return spec_reading.unsimulated(self.unsimulated)

    def why_unchecked(self, check: str) -> str:
        """Why the block's `unchecked` says that `check` has nothing to
        read; "" where it doesn't name it."""
        return self.listed_unchecked.get(check, "")


@dataclass
class Reports:
    """A process's reports, each as its check's action wrote it; None, or
    none, for a check that the block doesn't have."""

    drc: verification_pb2.DrcReport | None = None
    # Every rule that a deck of DRC's action checked, by name, where its
    # report lists them (KLayout's categories, in `drc.lyrdb` of the
    # action's files), by which the DRC test tells a listed rule that no
    # longer fails from one that names none.
    drc_rules: list[str] = field(default_factory=list)
    lvs: verification_pb2.LvsReport | None = None
    signoff: report_pb2.SignoffReport | None = None
    matching: verification_pb2.MatchingReport | None = None
    symmetry: verification_pb2.SymmetryReport | None = None
    electromigration: verification_pb2.ElectromigrationReport | None = None
    voltages: voltages_report_pb2.VoltagesReport | None = None
    resistor_currents: resistor_currents_report_pb2.ResistorCurrentsReport | None = None
    preferred_resistor_currents: (
        resistor_currents_report_pb2.ResistorCurrentsReport | None
    ) = None
    high_voltage_wells: high_voltage_wells_report_pb2.HighVoltageWellsReport | None = (
        None
    )
    poly_currents: poly_currents_report_pb2.PolyCurrentsReport | None = None
    narrow_poly: poly_currents_report_pb2.PolyCurrentsReport | None = None
    hot_carriers: hot_carriers_report_pb2.HotCarriersReport | None = None
    diode_bias: diode_bias_report_pb2.DiodeBiasReport | None = None
    spec: list[spec_report_pb2.SpecReport] = field(default_factory=list)
    postlayout: list[spec_report_pb2.SpecReport] = field(default_factory=list)
    # The circuit that the layout's action drew, from which the guidelines
    # that a spec's limit holds tell which blocks they are of.
    circuit: circuit_pb2.Package | None = None


# How a line rates its check, as its first column says it after the check
# (decided by the user, 2026-10-30, proposals/done/signoff.md, decision 9,
# and 2026-11-22, proposals/done/exceptions_file.md, decisions 4 and 5):
# OK where the check identified no issue; Not OK where a rule's check
# identified one, also one that the block accepts in its exceptions file, or
# that leaves the block unfinished; Not followed where a guideline's check
# identified one, declined or undeclined (including cuts its parameters
# state remain single), so that Not OK counts broken rules alone;
# Unchecked where the block leaves it unchecked, as it could change: what
# its exceptions file's `unchecked` lists (which a block without a
# spec, or whose spec declares no DC state and no activity, must, as its
# tests fail it until then), a block without a spec or a layout, and a
# guideline that only a limit of its spec can hold where the spec states
# none (`spec_held_lines`); and
# Unsupported where Ledare can't check it yet in what the block has, what it
# has no rules for yet: of the matching test, a matched group of instances;
# of the symmetry check and the drops, a group of capacitors, resistors or
# instances, and a group whose members are in parallel, which the extracted
# netlist can't tell apart; and a hazard that the PDK's descriptor, which is
# Ledare's, doesn't answer, which `DescriptorTest` refuses. Unlisted, which
# the table neither lists nor counts (`lines` drops it), where the PDK
# doesn't support checking it in what the block has: a hazard that the PDK
# answers unchecked, or what no source gives a figure for. A hazard answered
# unchecked until the step of signoff.md that builds its check, as the PDKs'
# sign-off files allow, would be Ledare's gap, but its line would be hidden
# with the PDK's, as an answer doesn't say whose reason it is: the first
# such hazard needs that said, in a field of the report by which this
# rates its line. What is the chip's has no line; the introduction names
# it.
# The user decided on 2026-10-31 not to list what the PDK doesn't support:
# "there is very little value in seeing that a check was not done because it
# can't be done because the PDK doesn't support it"; and to list Ledare's
# gaps, which layout_coverage.md records too: "maybe it would be useful to
# list Ledare functionality gaps in the signoff docs too. That could be
# something that a block author wants to know about. Showing them as
# unsupported could be helpful". The chip's line left out, and the
# Unsupported lines counted after a semicolon, as !305 counted them, were
# proposed with !309. A device that the block chose, a resistor that the PDK
# gives no figure, a group of capacitors, isn't an opt-out. A check of part
# of what its line names is rated on that part; a line that is unchecked
# through the block and through the PDK or Ledare too is Unchecked where the
# block could change it; and one that the PDK and Ledare both leave
# unchecked is rated by which of them would have to change for it to be
# checked, Unsupported where Ledare would, whether or not the PDK would too.
OK = "OK"
NOT_OK = "Not OK"
NOT_FOLLOWED = "Not followed"
UNCHECKED = "Unchecked"
UNSUPPORTED = "Unsupported"
UNLISTED = "Unlisted"


@dataclass(frozen=True)
class Line:
    """A line of the table: the check, what checked the block, what came of
    it, and its rating (`OK`, `NOT_OK`, `NOT_FOLLOWED`, `UNCHECKED`,
    `UNSUPPORTED` or `UNLISTED`, which the table doesn't list); and what its
    result rests on that the PDK doesn't publish, which follows its rating:
    "with Ledare's estimated resistor mismatch"."""

    check: str
    by: str
    result: str
    status: str
    resting: str = ""
    basis: str = "rule"


def ratio(value: float) -> str:
    """`value`, a ratio to a figure, to two significant figures: "0.88",
    "1.0", "0.077", "3.7", "12"; "∞" for one infinitely over its figure."""
    if math.isinf(value):
        return "∞"
    if value == 0:
        return "0"
    rounded = round(value, 1 - math.floor(math.log10(abs(value))))
    if rounded == 0:
        return "0"
    return f"{rounded:.{max(1 - math.floor(math.log10(abs(rounded))), 0)}f}"


def _and(words: Sequence[str]) -> str:
    """ "a", "a and b", "a, b and c"."""
    if len(words) <= 1:
        return "".join(words)
    return f"{', '.join(words[:-1])} and {words[-1]}"


def _code(text: str) -> str:
    return f"`{text}`"


def _purposes(attributions: Iterable[rules_pb2.PurposeAttribution]) -> str:
    """The purposes of a guideline that its answer gives, each in words,
    marked as the DRC package's reading where every attribution of it is,
    rather than the manual's words: "manufacturing yield (the DRC package's
    reading) and matching variation"."""
    sources: dict[str, set[int]] = {}
    for entry in attributions:
        name = rules_pb2.GuidelinePurpose.Name(entry.purpose).replace("_", " ")
        sources.setdefault(name, set()).add(entry.source)
    return _and(
        [
            f"{name} (the DRC package's reading)"
            if found == {rules_pb2.package_reading}
            else name
            for name, found in sorted(sources.items())
        ]
    )


def _named(items: Sequence[str], most: int = 3) -> str:
    """`items`, each as code, the first `most` and how many more where
    there are more than one more."""
    named = [_code(item) for item in items]
    if len(named) > most + 1:
        return f"{', '.join(named[:most])} and {len(named) - most} more"
    return _and(named)


@dataclass(frozen=True)
class Worst:
    """A line's worst ratio, to two significant figures (`top`), and every
    item at it (`items`), those over their figures first, each in natural
    order (`_natural`); and those of them above their figure that meet it
    within the tolerance of the analysis that gave them (`within`), which the
    line then says."""

    top: str
    items: list[str]
    within: tuple[str, ...] = ()


def _at_worst(worst: Worst, of: str) -> str:
    """The worst ratio, `worst` as `_worst` gives it, to `of`, its figure,
    and the items at it, how many where there are more than a few; and,
    where they meet it above it, within the tolerance of the analysis that
    gave them, that they do: "Worst 1.1 of 0.1 V, `MP: forward V_DB`, which
    meets it within the tolerance of the analysis that gave it"."""
    named = _named(worst.items)
    if len(worst.items) > 4:
        named = f"{len(worst.items)} items, {named}"
    text = f"Worst {worst.top} of {of}, {named}"
    if not worst.within:
        return text
    one = len(worst.within) == 1
    meet = (
        f"{'meets' if one else 'meet'} it within the tolerance{'' if one else 's'} "
        f"of the {'analysis' if one else 'analyses'} that gave {'it' if one else 'them'}"
    )
    if len(worst.within) == len(worst.items):
        return f"{text}, which {meet}"
    return f"{text}; {_named(worst.within)} {meet}"


def _join(parts: Iterable[str]) -> str:
    """`parts`, sentences each, joined, without the last one's full stop."""
    return ". ".join(part.strip().rstrip(".") for part in parts if part.strip())


def _natural(item: str) -> list[str | int]:
    """`item`'s order among items: its numbers by value, so that M9 comes
    before M10."""
    return [int(part) if part.isdigit() else part for part in re.split(r"(\d+)", item)]


# A ratio above 1 by no more than this is at its figure: a float's rounding
# of a figure met exactly, as 1.1 × 3.3 V against 3.63 V, 1.0000000000000002
# of it.
_AT_FIGURE = 1e-9


def _worst(
    found: Iterable[tuple[str, float, bool]],
) -> Worst | None:
    """The worst ratio of `found`, items with their ratios and whether their
    test holds them over their figures, to two significant figures, and
    every item at it, those over their figures first, each in natural order
    (`_natural`); None for none. Whether an item is over is its test's,
    within the tolerance of the analysis that gave it, so that an item at its
    figure exactly comes after those beyond it whatever the solver's noise.
    Where any item is over, the worst is the most of those that are, and
    the items at it are those over and those at most their figures, so that
    a Not OK line names what falls short, not an item above its figure that
    meets it within that tolerance (!341); where none is, the items at it
    above their figures meet them within that tolerance, which the line says
    (`Worst.within`)."""
    held = [(item, value, over) for item, value, over in found if not math.isnan(value)]
    if not held:
        return None
    above = {item for item, value, _ in held if value > 1 + _AT_FIGURE}
    if any(over for _, _, over in held):
        top = ratio(max(value for _, value, over in held if over))
        at = {
            item: over
            for item, value, over in held
            if ratio(value) == top and (over or item not in above)
        }
    else:
        top = ratio(max(value for _, value, _ in held))
        at = {item: over for item, value, over in held if ratio(value) == top}
    items = sorted(at, key=lambda item: (not at[item], _natural(item)))
    return Worst(top, items, tuple(i for i in items if not at[i] and i in above))


def _failing(check: str, by: str, problems: Sequence[str]) -> Line:
    """The line of a check whose test fails, `problems`: Not OK."""
    return Line(check, by, _fails(problems), NOT_OK)


def _fails(problems: Sequence[str]) -> str:
    """A check's result where its test fails: what fails it, as the test
    says it."""
    return "Fails: " + "; ".join(problems)


def _bound(at_most: float, least: bool, counted: str = "") -> str:
    """The bound that an entry accepts, `at_most`, the worst ratio to the
    check's figure: of a figure that is a least (`least`), whose ratio is the
    figure's to the value, as the value's least ratio to the figure, as the
    table gives a least's ratios ("at least 0.89 of the figure"); of a check
    whose entries pin a count of what it counts, `counted`, that count ("2
    Us")."""
    if counted:
        count = round(at_most)
        return f"{count} {counted}{'' if count == 1 else 's'}"
    if least:
        return f"at least {ratio(1 / at_most)} of the figure"
    return f"at most {at_most:g}"


def _accepts(
    entries: Mapping[str, listing.Entry],
    detail: Mapping[str, str] | None = None,
    least: bool = False,
    counted: str = "",
) -> list[str]:
    """What the block accepts of a check, `entries` by item, a sentence a
    reason, its items by the bound that they accept (`_bound`), each with
    its `detail`."""
    by_why: dict[str, dict[float | None, list[str]]] = {}
    for item, entry in sorted(entries.items()):
        note = (detail or {}).get(item, "")
        text = _code(item) + (f" ({note})" if note else "")
        by_why.setdefault(entry.why, {}).setdefault(entry.at_most, []).append(text)
    sentences = []
    for why, bounds in by_why.items():
        clauses = [
            _and(items)
            + (
                ""
                if at_most is None
                else f" ({'each ' if len(items) > 1 else ''}{_bound(at_most, least, counted)})"
            )
            for at_most, items in sorted(
                bounds.items(), key=lambda bound: bound[0] or 0.0
            )
        ]
        sentences.append(f"Accepts {_and(clauses)}: {why}")
    return sentences


def _listing(
    check: str,
    listed: Listed,
    detail: Mapping[str, str] | None = None,
    least: bool = False,
) -> list[str]:
    """What the block lists of `check`: what it accepts (`_accepts`, of a
    figure that is a least where `least`), and that listing it marks the
    block unfinished, where it does (`_unfinished`)."""
    entries = listed.entries(check)
    counted = answers_reading.COUNTED.get(check, "")
    return _accepts(entries, detail, least, counted) + _unfinished(
        check, entries, listed
    )


def _opted_out(name: str, check: str, listed: Listed, unchecked: str) -> Line:
    """The line `name` of `check`, which has nothing to read: the block's
    reason, as its exceptions file lists it in `unchecked`, said so, Unchecked;
    else the report's own, `unchecked`, alone, Unlisted. Each test fails
    a block with nothing to read of its own (no spec, a spec that declares
    no DC state and no activity) that its exceptions file doesn't list, so the
    report's own reason here is the PDK's, that it answers the hazard
    unchecked (`pool_measuring.unchecked`); `lines` reads it for every
    hazard that the PDK answers so, and `_unanswered_line` gives that
    hazard's line in its place."""
    why = listed.why_unchecked(check)
    if why:
        return Line(
            name, "", f"Unchecked, as its exceptions file lists: {why}", UNCHECKED
        )
    return Line(name, "", unchecked, UNLISTED)


# Ledare's layer of wells, the same on every PDK, which the high-voltage
# wells' check counts (layout/connectivity.py's `NWELL`), named here as the
# table's line names it, without the cells' library that holds it.
_WELL = "nwell"


def _absent(name: str, inventory: str, result: str) -> Line:
    """The line of a check of the electromigration check's pool where the
    block has none of what it holds, as its report counts it: OK, as
    nothing is at risk, checked by that count, `inventory`, which names
    where it counted and what, not by the hazard's source, whose figure
    held nothing."""
    return Line(name, inventory, result, OK)


def _unfinished(
    check: str, entries: Mapping[str, listing.Entry], listed: Listed
) -> list[str]:
    """That listing `entries` of `check` marks the block unfinished, where
    it does."""
    if not entries or check not in listed.unfinishing:
        return []
    them = "it" if len(entries) == 1 else "them"
    return [f"Listing {them} marks the block unfinished: no other block can use it"]


def _qualified(source: str, guideline: bool) -> str:
    """A hazard's figures' source, and whether it states them as a
    guideline."""
    return source + (", a guideline" if guideline else "")


def _hooks(states: Sequence[str], activities: Sequence[str]) -> str:
    """The DC states and the activities that a check read, by their
    methods' names."""
    parts = []
    if states:
        parts.append(f"the DC state{'s' if len(states) > 1 else ''} {_and(states)}")
    if activities:
        parts.append(
            f"the activit{'ies' if len(activities) > 1 else 'y'} {_and(activities)}"
        )
    return _and(parts)


def _refusals(no_operating_point: str, no_activity: str) -> list[str]:
    """What a check left out as the spec refuses it, with the spec's
    reasons."""
    return [
        f'No {what}: "{why}", as the spec says'
        for what, why in (("DC state", no_operating_point), ("activity", no_activity))
        if why
    ]


def _unit(unit: str) -> str:
    return {"um": "µm", "um^2": "µm²"}.get(unit, unit)


# The checks' keys whose words aren't the key's.
_TITLES = {
    "drc": "DRC",
    "high_voltage_wells": "High-voltage wells",
    "mos_capacitor_area": "MOS capacitors' gate area",
    "routing_over_resistors": "Routing over resistors",
    "self_heating": "Self-heating",
    "source_tap_distance": "Source's distance to its taps",
    "speed_critical_fanout": "Speed-critical fanout",
    "u_shaped_diffusion": "U-shaped diffusion",
}


def _title(check: str) -> str:
    """A check's key in words, as its line names it: "Tap distance"."""
    return _TITLES.get(check, check.replace("_", " ").capitalize())


def _deck(deck: verification_pb2.DrcDeck) -> str:
    """A deck that ran, with its options: "KLayout's `sky130A_mr.drc` with
    `feol=true` and `beol=true`"."""
    text = f"{_TOOLS.get(deck.kind, 'The deck')} {_code(deck.deck)}"
    if deck.options:
        text += " with " + _and([_code(option) for option in deck.options])
    return text


def drc_verdict(
    report: verification_pb2.DrcReport,
    answers: signoff_pb2.Signoff,
    listed: Listed,
    rules: Sequence[str] = (),
) -> dict[str, list[str]]:
    """What fails `report` by what the block lists for `drc` and for each
    hazard that a deck of `answers` answers, by key, as the DRC test judges
    it (`answers_reading.drc_problems`), with `rules`, every rule that a
    deck checked (`Reports.drc_rules`)."""
    keys = [answers_reading.DRC, *catalogue.decked(answers)]
    known = {key: listed.entries(key) for key in keys}
    return answers_reading.drc_problems(
        report, answers, {key: items for key, items in known.items() if items}, rules
    )


def _rules_result(
    key: str,
    found: Sequence[answers_reading.DrcFinding],
    problems: Sequence[str],
    listed: Listed,
) -> tuple[str, str]:
    """What came of the rules of `key`, `drc` or a hazard that a deck
    answers, that fail, `found`, by what the block lists of them, and what
    fails them, `problems`, the DRC test's under the key (`drc_verdict`),
    and its rating: Not OK where a rule fails, whether the block lists it or
    not."""
    if problems:
        return _fails(problems), NOT_OK
    counts: dict[str, int] = {}
    for finding in found:
        counts[finding.item] = counts.get(finding.item, 0) + finding.rule.violations
    if not counts:
        return "No violations", OK
    detail = {
        item: f"{count} violation{'' if count == 1 else 's'}"
        for item, count in counts.items()
    }
    return _join(_listing(key, listed, detail)), NOT_OK


def left_out(omissions: Iterable[signoff_pb2.Omission]) -> list[str]:
    """What a check leaves out of the PDK's sources, as its answers say
    (`LeftOut`), a sentence each, its `what` the subject of its `reason`:
    "Density isn't checked: its rules are a die's, ..."."""
    return [f"{o.what} {o.reason}" for o in omissions]


def matching_left_out(
    answers: signoff_pb2.Signoff,
    estimated: Sequence[estimated_figure_pb2.EstimatedFigure] = (),
) -> list[signoff_pb2.Omission]:
    """What the matching line says of a PDK's sources beside its rules,
    where they held a group: what they leave out (`left_out.matching`), and
    the non-minimum size by the PDK's answer (`matching.sizes`): the
    source that it holds, and whether its source states it as a guideline
    (decision 5), or why it isn't checked, where the PDK answers it
    unchecked and the test doesn't measure it; or, where `answers` are
    filled from Ledare's estimate, which the matching report names
    (`estimated`), the estimate that it holds."""
    omissions = list(answers.left_out.matching)
    sizes = answers.matching.sizes
    kind = sizes.WhichOneof("answer")
    if kind == "unchecked":
        omissions.append(
            signoff_pb2.Omission(
                what="Non-minimum size",
                reason=f"isn't checked: {sizes.unchecked.reason}",
                guideline=sizes.guideline,
            )
        )
    elif kind == "least_multiple":
        by = next(
            (f"by {_estimate(e)}" for e in estimated if e.field == "sizes"),
            f"from {_qualified(sizes.source, sizes.guideline)}",
        )
        omissions.append(
            signoff_pb2.Omission(
                what="Non-minimum size",
                reason=f"holds {sizes.least_multiple:g} times each class's least L and W, {by}",
                guideline=sizes.guideline,
            )
        )
    return omissions


def drc_line(
    report: verification_pb2.DrcReport,
    answers: signoff_pb2.Signoff,
    listed: Listed,
    verdict: Mapping[str, Sequence[str]],
) -> Line:
    """DRC: the decks that ran, but those of a hazard alone (`WHOLE`), and
    the rules of no hazard that a deck answers, by the DRC test's
    `verdict` (`drc_verdict`), with what the decks as they ran leave out,
    as the PDK's answers say (`LeftOut.drc`)."""
    found = [
        f
        for f in answers_reading.drc_findings(report, answers)
        if f.key == answers_reading.DRC
    ]
    decks = [deck for deck in report.decks if deck.kind not in catalogue.WHOLE]
    result, status = _rules_result(
        answers_reading.DRC, found, verdict.get(answers_reading.DRC, []), listed
    )
    return Line(
        "DRC",
        "; ".join(_deck(deck) for deck in decks),
        _join([result, *left_out(answers.left_out.drc)]),
        status,
    )


def deck_line(
    hazard: str,
    answer: Any,
    report: verification_pb2.DrcReport,
    answers: signoff_pb2.Signoff,
    listed: Listed,
    verdict: Mapping[str, Sequence[str]],
) -> Line:
    """A hazard that a deck answers (`answer.deck`), as DRC's action ran it:
    the deck, a deck of the hazard alone with its options, another by the
    rules of it that report the hazard, and the rules that the answer
    claims that fail, by the DRC test's `verdict` (`drc_verdict`)."""
    rules = answer.deck
    decks = [deck for deck in report.decks if deck.kind == rules.deck]
    if rules.deck in catalogue.WHOLE:
        by = "; ".join(_deck(deck) for deck in decks)
    else:
        by = "; ".join(
            f"{_TOOLS.get(deck.kind, 'The deck')} {_code(deck.deck)}, by the "
            f"{len(rules.rules)} of its rules that report the hazard"
            for deck in decks
        )
    if answer.source:
        by += f" ({_qualified(answer.source, answer.guideline)})"
    found = [
        f for f in answers_reading.drc_findings(report, answers) if f.key == hazard
    ]
    return Line(
        _title(hazard),
        by,
        *_rules_result(hazard, found, verdict.get(hazard, []), listed),
    )


def lvs_line(report: verification_pb2.LvsReport) -> Line:
    """LVS: whether the layout's devices, sizes, connections and bodies are
    the schematic's, as its test holds them."""
    by = "Magic's extraction, compared with the schematic by netgen"
    if report.netlists_match and report.properties_match:
        return Line("LVS", by, "Devices, sizes, connections and bodies match", OK)
    problems = [report.result]
    if not report.properties_match:
        problems.append("device sizes differ")
    problems.extend(report.unlike_sizes)
    return _failing("LVS", by, problems)


# The matching rule that a group's waivers of the keep-off concern, GF180MCU's
# MP.10 (matching.py's `NO_UNRELATED_CONDUCTORS`).
_NO_UNRELATED = "no unrelated conductors"


def _waived(group: verification_pb2.MatchingGroup) -> list[str]:
    """The matching line's words for the waivers of `group`'s keep-off,
    where a drawing states one: each waiver with its reason and the share
    of a member's area that its own drawing's conductors cover there
    (`MatchingRule.crossings`), as each covers its own drawing's alone;
    and each other drawing's conductors over or under the group, which no
    waiver covers. The cell that holds the group names its own waiver as
    the group's, a subcell's or another drawing's by its path."""
    waivers = {w.drawing: w.why for w in group.waivers}
    if not waivers:
        return []
    holder = group.name.partition(":")[0] if ":" in group.name else ""
    shares = {c.drawing: c.percent for rule in group.rules for c in rule.crossings}
    # The rule measures a transistor's gates, a resistor's strips and a
    # capacitor's plates, and conductors under them as well as over them.
    units = f"over or under {_code(group.name)}"
    found = []
    for drawing in sorted(waivers.keys() | shares.keys()):
        own = f"{_code(drawing)}'s own drawing" if drawing else "the cell's own drawing"
        share = (
            f" ({three_digits(shares[drawing])} % of a member's area)"
            if drawing in shares
            else ""
        )
        if drawing in waivers:
            where = "" if drawing == holder else f" in {own}"
            found.append(
                f"Allows unrelated conductors {units}{where}{share}: {waivers[drawing]}"
            )
        else:
            found.append(
                f"Unrelated conductors {units} in {own}{share}, which no waiver covers"
            )
    return found


def matching_line(
    report: verification_pb2.MatchingReport,
    listed: Listed,
    omissions: Iterable[signoff_pb2.Omission] = (),
) -> Line:
    """The matching test: each matched group's geometric intents at its
    level, as the drawn cell meets them, with what its rules leave out of
    the PDK's guidelines, `omissions` (`LeftOut.matching`), where they held
    a group."""
    estimated = {e.estimate: e for e in report.estimated}
    limits = {
        rule.estimate: rule.limit
        for group in report.groups
        for rule in group.rules
        if rule.estimate
    }
    taken = _taken(listed, matching_estimates_listing.ESTIMATES, report.pdk)
    taking: list[str] = []
    if not report.error:
        taking = matching_reading.as_taken(report, taken)
        matching_reading.mark_known(
            report, matching_reading.rules_of(listed.entries(_MATCHING))
        )
    problems = taking + matching_reading.problems(report)
    # The estimates of which a group's rule falls short, as the block takes
    # them.
    short = {
        rule.estimate
        for group in report.groups
        for rule in group.rules
        if rule.estimate and not rule.passed
    }
    held = [("non-minimum size", e) for e in estimated.values()]
    given = [
        _given(e, taken, {"": limits.get(name, 0.0)}, "times the least")
        for name, e in estimated.items()
        if name in taken.overridden and e.held
    ]
    declined = [
        _declined(e, taken)
        for name, e in estimated.items()
        if name in taken.declined and e.held
    ]
    if declined:
        # The non-minimum size by Ledare's estimate, which the block
        # declines: unchecked, with its reason.
        omissions = [o for o in omissions if o.what != "Non-minimum size"] + [
            signoff_pb2.Omission(
                what="Non-minimum size", reason=f"isn't checked: {why}"
            )
            for why in declined
        ]
    left = left_out(omissions)
    groups = [f"{_code(group.name)} ({group.level})" for group in report.groups]
    by = (
        f"The geometric intents of {_and(groups)}"
        if groups
        else "The matched groups' geometric intents"
    )
    # The groups whose units a drawing of the block allows other nets'
    # conductors over or under, each waiver with its reason, as the routing
    # lowering kept nothing of that drawing's off them, said whether the
    # line fails or not.
    waived = [part for group in report.groups for part in _waived(group)]
    if problems:
        return Line(
            "Matching",
            by,
            _join([_fails(problems), *waived]),
            NOT_OK,
            _rests_on(held, taken, NOT_OK, short),
        )
    if not report.groups:
        return Line("Matching", by, "No matched group", OK)
    entries = listed.entries(_MATCHING)
    parts = _listing(_MATCHING, listed)
    inner: dict[str, list[str]] = {}
    for group in report.groups:
        rules = [rule.rule for rule in group.rules if not rule.passed and rule.inner]
        if rules:
            holder = group.name.partition(":")[0].partition("/")[0]
            inner.setdefault(holder, []).append(f"{_code(group.name)} ({_and(rules)})")
    parts += [
        f"{_and(held)} fall{'s' if len(held) == 1 else ''} short as in "
        f"{holder}'s cell by itself, which its block's own test checks"
        for holder, held in inner.items()
    ]
    parts += [
        f"{_code(group.name)} not checked: {group.unchecked}"
        for group in report.groups
        if group.unchecked
    ]
    parts += waived
    # A shortfall that a placed block's own test checks is an issue of the
    # cell too, which the child's listing accepts.
    status = NOT_OK if entries or inner else OK
    lead = "Every other rule met" if entries or inner else "Every rule met"
    # Unsupported only where nothing was found: a shortfall, the block's own
    # or a placed block's, is an issue whatever else is unchecked. A group
    # is unchecked as its members are instances, which Ledare has no rules
    # for yet (`matching._unchecked`). Unchecked
    # where the block declines an estimate that held a group, as it leaves
    # that rule out.
    if not (entries or inner) and all(group.unchecked for group in report.groups):
        status, lead = UNSUPPORTED, "No group checked"
        # What the rules leave out of the source's guidelines is said where
        # they held a group.
        left = []
    elif status == OK and declined:
        status = UNCHECKED
    meeting = [
        _meeting(e, "Non-minimum size", "group")
        for name, e in estimated.items()
        if status == NOT_OK and e.held and name not in short | set(taken.declined)
    ]
    sizes = [i for i, words in enumerate(left) if words.startswith("Non-minimum size")]
    if meeting and sizes:
        # The size's own sentence names the estimate: it says that every
        # group meets it, in place of a sentence of its own.
        left[sizes[0]] += "; every group that it holds meets it"
        meeting = []
    return Line(
        "Matching",
        by,
        _join([lead, *parts, *given, *left, *meeting]),
        status,
        _rests_on(held, taken, status, short),
    )


def _matching_basis_lines(
    report: verification_pb2.MatchingReport,
    answers: signoff_pb2.Signoff,
    listed: Listed,
) -> list[Line]:
    """Separate the PDK's matching guidelines from intent requirements."""
    omissions = matching_left_out(answers, report.estimated)
    sizes = answers.matching.sizes
    guide_rules = {entry.name for entry in answers.matching.guideline_rules}
    if sizes.guideline:
        guide_rules.add("non-minimum size")
    if not guide_rules and not any(item.guideline for item in omissions):
        return [matching_line(report, listed, omissions)]

    def selected(
        keep_guidelines: bool,
    ) -> tuple[verification_pb2.MatchingReport, Listed]:
        separate = verification_pb2.MatchingReport()
        separate.CopyFrom(report)
        for group in separate.groups:
            rules = [
                rule
                for rule in group.rules
                if (rule.rule in guide_rules) == keep_guidelines
            ]
            del group.rules[:]
            group.rules.extend(rules)
            # A waiver of the keep-off goes with the rule that it waives, no
            # unrelated conductors, on that rule's line alone, with its
            # drawing's share there.
            if (_NO_UNRELATED in guide_rules) != keep_guidelines:
                del group.waivers[:]
        if not keep_guidelines:
            separate.ClearField("estimated")
        else:
            separate.ClearField("untested")
        listed_entries = dict(listed.listed_entries)
        if _MATCHING in listed_entries:
            listed_entries[_MATCHING] = {
                item: entry
                for item, entry in listed_entries[_MATCHING].items()
                if (item.rpartition(": ")[2] in guide_rules) == keep_guidelines
            }
        return separate, replace(
            listed,
            listed_entries=listed_entries,
            taken=listed.taken if keep_guidelines else listing.Taken({}, {}, {}),
        )

    rules_report, rules_listed = selected(False)
    guide_report, guide_listed = selected(True)
    rule_line = matching_line(
        rules_report,
        rules_listed,
        [item for item in omissions if not item.guideline],
    )
    guide_line = matching_line(
        guide_report,
        guide_listed,
        [item for item in omissions if item.guideline],
    )
    sources = [entry.source for entry in answers.matching.guideline_rules]
    if sizes.guideline and sizes.source:
        sources.append(sizes.source)
    basis = _and(sorted(set(sources)))
    return [
        rule_line,
        replace(
            guide_line,
            check="Matching guidance" if len(guide_rules) > 1 else "Matched pair size",
            by=f"The matched groups' intents; {basis}; for matching variation",
            result=_join(
                [
                    guide_line.result,
                    "Intent scope: devices in matched groups; other devices are outside this guideline check",
                ]
            ),
            status=NOT_FOLLOWED if guide_line.status == NOT_OK else guide_line.status,
            basis="guideline",
        ),
    ]


def _drops(group: verification_pb2.GroupParasitics) -> bool:
    return any(rule.rule == mirror_rules.DROPS for rule in group.rules)


def _units_rest(report: verification_pb2.SymmetryReport, drops: bool) -> str:
    """What the drops' rules (`drops`), or the other rules, of `report`'s
    groups of resistors and capacitors rest on of Ledare's choosing, the
    spread of two units that their limits are a fraction of, as a line's
    `resting` says it: "with Ledare's estimated resistor mismatch", each
    once, joined by semicolons; "" for none."""
    found = dict.fromkeys(
        rule.resting
        for group in report.groups
        for rule in group.rules
        if rule.resting and (rule.rule == mirror_rules.DROPS) == drops
    )
    return "; ".join(found)


def symmetry_lines(
    report: verification_pb2.SymmetryReport, listed: Listed
) -> tuple[Line, Line]:
    """The symmetry test's two checks: the parasitics of its mirrored pairs'
    nets against their mirror images', with the matched groups' parasitic
    rules but the drops (`symmetry`); and the matched groups' drops at the
    typical DC state (`drops`)."""
    known = reading.symmetry_listing_of(
        listed.entries(reading.SYMMETRY),
        listed.entries(reading.DROPS),
        listed.why_unchecked(reading.DROPS),
    )
    problems = reading.parasitic_problems(
        report, known.parasitics
    ) + reading.rule_problems(report, known.rules)
    drops_problems = reading.drops_problems(report, known.drops, known.no_drops)
    symmetry = _symmetry_line(report, listed, problems)
    drops = _drops_line(report, listed, drops_problems, known.no_drops)
    return (
        replace(symmetry, resting=_units_rest(report, drops=False)),
        replace(drops, resting=_units_rest(report, drops=True)),
    )


def gaps_alike_line(report: report_pb2.SignoffReport) -> Line:
    """The gaps between native rows that the block's cells state held
    equal (`stated_gaps_alike`), as their cells record them: OK where each
    statement's gaps stand equal, Not OK where a statement's don't, and
    Unlisted where no cell states one. Each gap's width is the cell's
    measure of it, between the envelopes of its two rows as the rows
    finally stand in the cell (`layout._gaps_alike`), not the statement's
    or the solve's. Each statement is listed with its gaps, their width and
    its reason, the cell's path before them, those of one cell and reason
    together; the drawing step states one for each set of gaps that a stick
    diagram's symmetry statements keep each other's images, which what
    checked it says."""
    if not report.stated_gaps_alike:
        return Line("Gaps held equal", "", "", UNLISTED)
    held: dict[tuple[str, str], list[str]] = {}
    apart: dict[tuple[str, str], list[str]] = {}
    for stated in report.stated_gaps_alike:
        widths = {g.width for g in stated.gaps}
        if len(widths) == 1:
            gaps = _and([f"{g.upper} to {g.lower}" for g in stated.gaps])
            found = f"{gaps}, {next(iter(widths)) / 1000:g} um"
            held.setdefault((stated.path, stated.why), []).append(found)
        else:
            found = _and(
                [f"{g.upper} to {g.lower} {g.width / 1000:g} um" for g in stated.gaps]
            )
            apart.setdefault((stated.path, stated.why), []).append(found)

    def listed(found: dict[tuple[str, str], list[str]], verb: str) -> list[str]:
        return [
            (f"{path}'s " if path else "") + "; ".join(sets) + f"{verb}: {why}"
            for (path, why), sets in found.items()
        ]

    by = (
        "The rows' gaps as drawn, between the rows' envelopes in the cell, "
        "which the routing's lowering holds equal where the layout states so "
        "(`alike`), as the drawing step states for the gaps that a stick "
        "diagram's symmetry statements keep each other's images"
    )
    if apart:
        return Line(
            "Gaps held equal",
            by,
            _join(listed(apart, " stand apart") + listed(held, "")),
            NOT_OK,
        )
    return Line("Gaps held equal", by, _join(listed(held, "")), OK)


def _symmetry_line(
    report: verification_pb2.SymmetryReport, listed: Listed, problems: list[str]
) -> Line:
    rules: dict[str, list[str]] = {}
    for group in report.groups:
        for rule in group.rules:
            if rule.rule != mirror_rules.DROPS:
                rules.setdefault(rule.rule, []).append(_code(group.group))
    compared = _and([f"the {rule} of {_and(groups)}" for rule, groups in rules.items()])
    if report.symmetric:
        pairs = "the parasitics of its mirrored pairs' nets, each against its mirror image's"
        compared = f"{pairs}, and {compared}" if compared else pairs
    by = compared[:1].upper() + compared[1:]
    if problems:
        return _failing("Symmetry", by, problems)
    uncompared = [
        f"{_code(group.group)} not compared: {group.not_checked}"
        for group in report.groups
        if group.not_checked
    ]
    if not compared:
        # Nothing at risk is OK; a group that Ledare can't compare, which
        # asks for a rule, leaves it unsupported: one of instances, which
        # it doesn't compare yet, or one whose
        # members are in parallel, on the same nets, which the extracted
        # netlist can't tell apart (`mirror.compare_groups`).
        if uncompared:
            return Line(
                "Symmetry",
                "",
                _join(
                    [
                        "No mirrored pairs, and no group compared by a parasitic "
                        "rule but the drops",
                        *uncompared,
                    ]
                ),
                UNSUPPORTED,
            )
        return Line(
            "Symmetry",
            "",
            "No mirrored pairs, nor a matched group whose intents ask for a "
            "parasitic rule but the drops: nothing to compare",
            OK,
        )
    entries = listed.entries(reading.SYMMETRY)
    parts = _listing(reading.SYMMETRY, listed)
    if report.unmirrored:
        parts.append(
            "Not compared as mirror images, as the pairs give them none: "
            + _and([_code(net) for net in report.unmirrored])
        )
    parts += uncompared
    return Line(
        "Symmetry",
        by,
        _join(["Every other rule met" if entries else "Every rule met", *parts]),
        NOT_OK if entries else OK,
    )


def _drops_line(
    report: verification_pb2.SymmetryReport,
    listed: Listed,
    problems: list[str],
    no_drops: str,
) -> Line:
    asking = [_code(group.group) for group in report.groups if _drops(group)]
    by = (
        f"The same drops of {_and(asking)} across their wiring, at "
        f"{report.typical_state}"
        if asking and report.typical_state
        else ""
    )
    if problems:
        return _failing("Drops", by, problems)
    if no_drops:
        return _opted_out("Drops", reading.DROPS, listed, no_drops)
    # A group that the symmetry check doesn't compare, which asks for a
    # parasitic rule, may ask for the drops too.
    uncompared = [
        f"{_code(group.group)} not compared: {group.not_checked}"
        for group in report.groups
        if group.not_checked
    ]
    if not asking and uncompared:
        return Line(
            "Drops",
            "",
            _join(["No compared group asks for the same drops", *uncompared]),
            UNSUPPORTED,
        )
    if not asking:
        return Line("Drops", "", "No matched group asks for the same drops", OK)
    entries = listed.entries(reading.DROPS)
    lead = "Every other group within its limit" if entries else "Within their limits"
    return Line(
        "Drops",
        by,
        _join([lead, *_listing(reading.DROPS, listed), *uncompared]),
        NOT_OK if entries else OK,
    )


def electromigration_line(
    report: verification_pb2.ElectromigrationReport,
    answer: Any,
    block: str,
    listed: Listed,
) -> Line:
    """The electromigration check: each net's wires and cuts against the
    limits of the PDK's source, `answer`'s, at the use's junction, at the
    DC states and over the activities' periods that the spec declares, and,
    where the source gives none, Ledare's estimates, which the report
    names, as the block takes them (`electromigration.as_taken`): a column
    above the PDK's hottest, "the 125 °C limits", and an unlimited layer's
    figures, "`contact`", each rated against where the line is OK or an
    item that it holds falls short; a declined one leaves its layer
    unchecked, the line Unchecked, as the block leaves it out."""
    check = electromigration.CHECK
    name = _title(check)
    taken = _taken(listed, electromigration_estimates_listing.ESTIMATES, report.pdk)
    # Ledare's figure of each estimate of a layer's, before the block's own
    # takes its place.
    ledares = {
        layer.estimate: layer.worst.limit_ma
        for net in report.nets
        for layer in net.layers
        if layer.estimate
    }
    problems = electromigration.as_taken(report, taken)
    problems += electromigration.judge(
        report,
        block,
        listed.why_unchecked(check),
        electromigration.wires_of(listed.entries(check)),
        {},
    )
    whole = electromigration.columns(report)
    held_by: dict[str, estimated_figure_pb2.EstimatedFigure] = {}
    for e in report.estimated:
        if e.held:
            held_by.setdefault(e.estimate, e)
    # What each estimate holds, in words: a column, its limits, or a
    # layer's figures, by the layer.
    holds = {
        estimate: f"the {e.figure} limits"
        if estimate in whole
        else _and([_code(part) for part in e.figure.split(": ")[1:2]])
        for estimate, e in held_by.items()
    }
    by = ""
    if report.states or report.activities:
        # The use's temperature is the conditions'; the limits' is said
        # where it is another, a column above it.
        column = (
            f", its limits at {report.limits_c:g} °C"
            if report.limits_c != report.temperature_c
            else ""
        )
        by = (
            f"{_qualified(answer.source, answer.guideline)}{column}: "
            f"{_hooks(report.states, report.activities)}, at {report.conditions}"
        )
    held_estimates: list[tuple[str, estimated_figure_pb2.EstimatedFigure]] = []
    given: list[str] = []
    for estimate, e in held_by.items():
        if estimate in taken.declined:
            continue
        what = f"{holds[estimate]} by {_estimate(e)}"
        if estimate in taken.overridden:
            what = f"{holds[estimate]} by the block's own figure, in place of {_estimate(e)}"
            own = (
                report.estimated_derating
                if estimate in whole
                else ledares.get(estimate, 0.0)
            )
            unit = estimates.Listed(
                *electromigration_estimates_listing.ESTIMATES[estimate]
            ).unit
            given.append(_given(e, taken, {"": own}, unit))
        held_estimates.append((holds[estimate], e))
        by += f"; {what}"
    layers = [(net, layer) for net in report.nets for layer in net.layers]
    # The estimates of which an item is over its limit, as the block takes
    # them.
    short = {layer.estimate for _, layer in layers if layer.estimate and layer.over}
    if problems:
        return Line(
            name,
            by,
            _fails(problems),
            NOT_OK,
            _rests_on(held_estimates, taken, NOT_OK, short),
        )
    if report.unchecked:
        return _opted_out(name, check, listed, report.unchecked)
    # Each layer's worst as the check judged it (`judged_of`).
    held = [
        (
            electromigration.item(net.net, layer.layer),
            electromigration.judged_of(layer.worst)[2],
            bool(layer.over),
        )
        for net, layer in layers
        if electromigration.judged_of(layer.worst)[1]
    ]
    worst = _worst(held)
    parts = [
        _at_worst(worst, "its limit")
        if worst
        else "No current in a wire or a cut that a source limits"
    ]
    parts += _listing(check, listed)
    parts += given
    unlimited = sorted(
        {
            layer.layer
            for _, layer in layers
            if not layer.worst.limit_ma and not layer.declined
        }
    )
    if unlimited:
        them = "it" if len(unlimited) == 1 else "them"
        parts.append(
            f"{_and([_code(layer) for layer in unlimited])} unchecked: no source "
            f"limits {them}"
        )
    declined: dict[str, list[str]] = {}
    for _, layer in layers:
        if layer.declined and _code(layer.layer) not in declined.get(
            layer.declined, []
        ):
            declined.setdefault(layer.declined, []).append(_code(layer.layer))
    parts += [f"{_and(them)} unchecked: {why}" for why, them in declined.items()]
    parts += _refusals(report.no_operating_point, report.no_activity)
    # Rated on what a limit holds: unlisted where no wire or cut that a
    # source limits carries current, but others do, as the PDK's sources
    # limit none of them; Unchecked where the block declines an estimate
    # that held some of it, as it leaves that part out.
    over = any(over for _, _, over in held)
    status = (
        NOT_OK
        if over
        else UNCHECKED
        if declined
        else OK
        if held or not unlimited
        else UNLISTED
    )
    parts += [
        _meeting(e, holds[e.estimate], "wire and cut")
        for _, e in held_estimates
        if status == NOT_OK and e.estimate not in short
    ]
    return Line(
        name, by, _join(parts), status, _rests_on(held_estimates, taken, status, short)
    )


# What a check's line says where it has no finding, by hazard, where that
# means that it holds nothing rather than that nothing falls short: the
def _estimate(found: estimated_figure_pb2.EstimatedFigure) -> str:
    """What checked a line by Ledare's estimate: "Ledare's rough estimate,
    from another PDK's rule, GF180MCU's LU.9 and LU.10, as SkyWater's
    latch-up rules are under NDA"."""
    return f"{found.firmness}, from {found.basis}, {found.source}, as {found.missing}"


def _taken(
    listed: Listed,
    entries: Mapping[str, tuple[tuple[str, ...], str, str, tuple[str, ...], str]],
    pdk: str,
    hazard: str = "",
) -> listing.Taken:
    """What the block takes of the estimates of `entries`, a reader's
    listing, that `pdk` has, of `hazard`'s answer alone where it is given,
    as the test of the check on `pdk` gets it: a block's decline holds on
    every PDK that has the estimate, so that one of another PDK's estimate
    reaches none of this PDK's lines."""
    return listed.taken.of(
        [
            name
            for name, entry in entries.items()
            if pdk in estimates.Listed(*entry).pdks
            and (not hazard or estimates.Listed(*entry).answers == hazard)
        ]
    )


def _against(found: estimated_figure_pb2.EstimatedFigure, taken: listing.Taken) -> str:
    """What a line's rating rests on of an estimate that its check held,
    which follows the rating: "against Ledare's rough estimate", or, where
    the block gives its own figure, "against the block's own figure, in
    place of Ledare's estimate"; "" where the block declines it, whose line
    says so in its result, or where the check held nothing to it."""
    if found.estimate in taken.declined or not found.held:
        return ""
    if found.estimate in taken.overridden:
        return "against the block's own figure, in place of Ledare's estimate"
    return f"against {found.firmness}"


def _rests_on(
    held: Iterable[tuple[str, estimated_figure_pb2.EstimatedFigure]],
    taken: listing.Taken,
    status: str,
    short: Collection[str],
) -> str:
    """What a line rated `status` rests on of the estimates that its check
    held, `held`, each after what it holds ("V_GB", or "" where it holds the
    whole line), "; " between them: of an OK line, each that held an item;
    of a Not OK one, only those of which an item falls short, `short`, by
    their names, as a line that is Not OK for what the PDK or Ledare's own
    rules hold isn't so against an estimate whose items meet it (a reading
    of proposals/done/estimates.md, "The sign-off table", the coordinator's call
    on !337)."""
    return "; ".join(
        f"{what} {words}".strip()
        for what, found in held
        if (words := _against(found, taken))
        and (status != NOT_OK or found.estimate in short)
    )


def _meeting(
    found: estimated_figure_pb2.EstimatedFigure, what: str, items: str = "item"
) -> str:
    """What an estimate held on a line that is Not OK for something else,
    every one of its `items` meeting it: "`V_GB` by Ledare's rough
    estimate, which every item that it holds meets"."""
    return f"{what} by {found.firmness}, which every {items} that it holds meets"


def _declined(found: estimated_figure_pb2.EstimatedFigure, taken: listing.Taken) -> str:
    """That the block declines the estimate, with its reason."""
    why = taken.declined[found.estimate]
    return (
        f"{found.firmness[0].upper()}{found.firmness[1:]} declined, as its "
        f"BUILD.bazel lists: {why}"
    )


def _given(
    found: estimated_figure_pb2.EstimatedFigure,
    taken: listing.Taken,
    estimated: Mapping[str, float],
    unit: str,
) -> str:
    """The block's own figures in place of the estimate's, `estimated`, by
    the figure's name, "" of an estimate of one, against them, with why:
    "Its BUILD.bazel gives 2 % in place of Ledare's rough estimate, 3 %:
    <why>"."""
    figures = _and(
        [
            f"{value:g} {unit}".strip() + (f" for {figure}" if figure else "")
            for figure, value in sorted(taken.figures[found.estimate].items())
        ]
    )
    estimate = _and(
        [
            f"{value:g} {unit}".strip() + (f" for {figure}" if figure else "")
            for figure, value in sorted(estimated.items())
        ]
    )
    why = taken.overridden[found.estimate]
    return f"Its BUILD.bazel gives {figures} in place of {found.firmness}, {estimate}: {why}"


# matched cuts' check finds the nearest item where none falls short, so it
# has none where the cell has no matched device, the MOS capacitors' where
# the circuit has no MOSFET wired as a capacitor, and the speed-critical
# fanout's where the block states no net speed-critical, which leaves it
# no stated net to check, as a block without a matched group leaves the
# matching test nothing, rated OK.
_NONE_HELD = {
    "matched_cuts": "No matched devices",
    "mos_capacitor_area": "No MOSFET wired as a capacitor",
    "speed_critical_fanout": "No net stated speed-critical",
}


def signoff_line(
    hazard: str, answer: Any, report: report_pb2.SignoffReport, listed: Listed
) -> Line:
    """A hazard that a check of the sign-off checks' action answers by the
    PDK's figures or rules (`answer`), from the cell and the circuit: its
    worst item against its figure, or what breaks its rule, as the sign-off
    test holds them (`answers_reading.signoff_problems`). Where the figure
    or the rule is Ledare's estimate, which the report names, the rating is
    against it, what checked the block is the estimate, and the block's
    decline or its own figure is as its test takes it
    (`answers_reading.as_taken`): declined, the line is Unchecked."""
    name = _title(hazard)
    by = _qualified(answer.source, answer.guideline)
    findings = [f for f in report.findings if f.hazard == hazard]
    estimated = [e for e in report.estimated if e.hazard == hazard]
    entries = listed.entries(hazard)
    one = report_pb2.SignoffReport(
        cell=report.cell,
        pdk=report.pdk,
        findings=findings,
        errors=[error for error in report.errors if error.hazard == hazard],
        estimated=estimated,
        stated=report.stated if hazard == "redundant_cuts" else [],
        stated_matched_cuts=(
            report.stated_matched_cuts if hazard == "matched_cuts" else []
        ),
    )
    limits = {f.estimate: f.limit for f in findings if f.estimate}
    # What the block takes of the estimates of this hazard alone, on this
    # PDK, as its test takes it of the sign-off checks' every hazard.
    taken = _taken(listed, signoff_estimates_listing.ESTIMATES, report.pdk, hazard)
    problems = answers_reading.as_taken(one, taken)
    findings = list(one.findings)
    given = ""
    for found in estimated:
        by = _estimate(found)
        if found.estimate in taken.overridden and found.held:
            by = f"The block's own figure, in place of {by}"
            unit = _unit(next((f.unit for f in findings), ""))
            given = _given(found, taken, {"": limits.get(found.estimate, 0.0)}, unit)
    held = [("", found) for found in estimated]
    # The estimates of which an item falls short, as the block takes them.
    short = {
        f.estimate for f in findings if f.estimate and answers_reading.falls_short(f)
    }
    problems += answers_reading.signoff_problems(
        one, {hazard: entries} if entries else {}
    )
    if problems:
        return Line(
            name, by, _fails(problems), NOT_OK, _rests_on(held, taken, NOT_OK, short)
        )
    if hazard not in report.checked:
        return _failing(name, by, [f"the report says that {hazard} didn't run"])
    declined = [e for e in estimated if e.estimate in taken.declined]
    if declined:
        return Line(name, by, _declined(declined[0], taken), UNCHECKED)
    stated = (
        _stated(report, listed)
        if hazard == "redundant_cuts"
        else _stated_enclosures(report)
        if hazard == "matched_cuts"
        else []
    )
    if not findings and stated and hazard == "matched_cuts":
        # Every matched device's cuts that the check holds the block
        # declines, which it accepts with its reason: Not OK.
        return Line(
            name, by, _join(stated), NOT_OK, _rests_on(held, taken, NOT_OK, short)
        )
    if not findings:
        if stated:
            # A stated single cut is a connection by one cut, which the
            # block accepts with its reason: Not OK, as an accepted
            # shortfall is.
            parts = ["Every other connection holds two cuts", *stated]
            return Line(
                name, by, _join(parts), NOT_OK, _rests_on(held, taken, NOT_OK, short)
            )
        lead = _NONE_HELD.get(hazard, "None falls short")
        return Line(
            name, by, _join([lead, given]), OK, _rests_on(held, taken, OK, short)
        )
    parts = []
    measured = [f for f in findings if f.limit]
    worst = _worst((f.item, f.ratio, answers_reading.falls_short(f)) for f in measured)
    least = [f for f in measured if f.at_least]
    if least:
        # A least, the value's ratio to it, the worst the lowest.
        top = ratio(min(f.value / f.limit for f in least))
        at = [f for f in least if ratio(f.value / f.limit) == top]
        worst = Worst(top, sorted({f.item for f in at}, key=_natural))
    if worst:
        limits_at = {
            (f.limit, f.unit, f.at_least) for f in measured if f.item in worst.items
        }
        limit, unit, at_least = next(iter(limits_at))
        of = (
            f"{'at least ' if at_least else ''}{limit:g} {_unit(unit)}"
            if len(limits_at) == 1
            else "their figures"
        )
        parts.append(_at_worst(worst, of))
    parts += _listing(hazard, listed, least=bool(least))
    parts += stated
    parts.append(given)
    falling = any(answers_reading.falls_short(f) for f in findings)
    status = NOT_OK if falling or stated else OK
    return Line(name, by, _join(parts), status, _rests_on(held, taken, status, short))


def _stated_enclosures(report: report_pb2.SignoffReport) -> list[str]:
    """The matched cuts' stated answers, the cuts of the matched devices
    that the block states keep their layers' own least enclosures, which it
    accepts: a sentence a statement, a placed block's with its path, with
    how many cuts it waives of how many devices, as G13's statements' read,
    "Accepts
    no_matched_enclosures (193 cuts of 14 devices): ..."
    (decisions/verification.md, "The matched cuts hold each matched
    device's contacts ...")."""
    return [
        f"Accepts no_matched_enclosures{f' of {s.path}' if s.path else ''} "
        f"({s.cuts} cut{'s' if s.cuts > 1 else ''} of {len(s.devices)} "
        f"device{'s' if len(s.devices) > 1 else ''}): {s.why}"
        for s in report.stated_matched_cuts
        if s.cuts
    ]


def _stated(report: report_pb2.SignoffReport, listed: Listed) -> list[str]:
    """The redundant cuts' stated answers, the single cuts on nets that the
    block states keep them, which it accepts, each with how many, and each
    via that drew them where the statement names the vias: a sentence a
    reason, as the other checks' lines say what they accept, "Accepts
    `inn: via1` (2) and `inp: via1` (2): ...", "Accepts `f1: via2` (1, at
    `via.E.sink1+3`): ..." (decisions/verification.md, "The redundant cuts
    hold every connection to two cuts ..."). The reason is the statement's,
    or for a block on a stick diagram, or one that places such a block,
    whose cells state theirs without one of their own, its exceptions file's
    entry's for the item (`listed.diagram`): an item that the file doesn't list
    keeps the statement's, which the test fails."""
    entries = listed.entries("redundant_cuts") if listed.diagram else {}
    by_why: dict[str, list[str]] = {}
    for stated in sorted(report.stated, key=lambda s: _natural(s.item)):
        at = f", at {_and([_code(v) for v in stated.at])}" if stated.at else ""
        entry = entries.get(stated.item)
        why = entry.why if entry is not None else stated.why
        by_why.setdefault(why, []).append(f"{_code(stated.item)} ({stated.cuts}{at})")
    return [f"Accepts {_and(items)}: {why}" for why, items in by_why.items()]


def _own_transients(
    met: Sequence[voltages_report_pb2.VoltageFinding],
) -> list[str]:
    """What the block's own figures for its classes' transients hold of
    `met`, the items over their DC figures over the activities' periods that
    meet them, a sentence a class: how many, the figure, the worst ratio to
    the DC figure and the longest time past it, each naming its items, and
    why the block gives it."""
    by_class: dict[str, list[voltages_report_pb2.VoltageFinding]] = {}
    for finding in met:
        by_class.setdefault(finding.device_class, []).append(finding)
    sentences = []
    for device_class, found in sorted(by_class.items()):
        figure = found[0].transient_figure
        limits = {f.limit_v for f in found}
        of = f"{next(iter(limits)):g} V" if len(limits) == 1 else "their DC figures"
        # To three significant figures, as two read "1.0" of an item past
        # 3.63 V by up to 4 % of it.
        top = f"{max(f.ratio for f in found):.3g}"
        worst = sorted({f.item for f in found if f"{f.ratio:.3g}" == top}, key=_natural)
        longest = max(f.past.fraction for f in found)
        at = sorted(
            {
                f.item
                for f in found
                if voltages_reading.percent(f.past.fraction)
                == voltages_reading.percent(longest)
            },
            key=_natural,
        )
        sentences.append(
            f"Its activities put {len(found)} item{'s' if len(found) > 1 else ''} "
            f"past {of}, within the "
            f"block's own figure for `{device_class}`'s transients, at most "
            f"{figure.peak:g} of the figure that holds each at DC for at most "
            f"{voltages_reading.percent(figure.duty)} of a period: worst "
            f"{top} of {of}, {_named(worst)}, and past it for at "
            f"most {voltages_reading.percent(longest)} of a period, {_named(at)}. "
            f"Its BUILD.bazel gives it in place of the DC figure: {figure.why}"
        )
    return sentences


# The voltage check keeps one listing key; only its presentation is split.
_VOLTAGE_PARTS = ("supply", "gate and channel", "junctions", "passives", "transients")


def _voltage_part(quantity: str) -> str:
    """The row of a measured quantity, or of an unmeasured listed item."""
    if quantity == "supply":
        return "supply"
    if quantity.startswith(("forward ", "reverse ")) or quantity in (
        "V_AC",
        "forward_bias",
        "reverse_bias",
    ):
        return "junctions"
    if quantity in ("V_AB", "across"):
        return "passives"
    return "gate and channel"


def _voltage_inventory(package: circuit_pb2.Package) -> set[str]:
    """Applicable rows when the check could not measure, from the circuit
    that its action read. No figure is judged from this inventory."""
    modules = {module.name: module for module in package.modules}
    found: set[str] = set()

    def walk(name: str) -> None:
        module = modules[name]
        if module.WhichOneof("body") != "netlist":
            return
        subjects = {
            "supply": ("mosfet", "pdk_resistor", "pdk_capacitor", "pdk_diode"),
            "gate and channel": ("mosfet",),
            "junctions": ("mosfet", "pdk_diode"),
            "passives": ("pdk_resistor", "pdk_capacitor"),
        }
        for part, fields in subjects.items():
            if any(
                device.HasField(field)
                for device in module.netlist.devices
                for field in fields
            ):
                found.add(part)
        for instance in module.netlist.instances:
            walk(instance.module)

    walk(package.top)
    return found


def voltages_lines(
    report: voltages_report_pb2.VoltagesReport,
    block: str,
    listed: Listed,
    circuit: circuit_pb2.Package | None = None,
) -> list[Line]:
    """Independent voltage rows, from one whole-check verdict. Apply the
    block's estimates and transient figures before splitting, and keep
    listing validation and node coverage whole. Each finding, accepted
    entry and issue then belongs to the row of its quantity; only findings
    held by a block's own transient figure move to Transients. Empty rows
    are Unlisted, like the table's other absent lines. `report` keeps what
    the action measured (`voltages_reading.hold`), so rendering it twice
    gives the same lines."""
    check = voltages_reading.CHECK
    taken = _taken(listed, voltages_estimates_listing.ESTIMATES, report.pdk)
    estimated = {
        (f.estimate, voltages_reading.figure_of(f)): f.limit_v
        for f in [*report.terminals, *report.transients]
        if f.estimate and not f.unchecked
    }
    holding = voltages_reading.hold(report, taken, listed.transient_figures)
    held = holding.report
    estimate_issues = holding.issues
    common: list[str] = []
    own_problems = holding.figure_problems
    known = listed.entries(check)

    def opt_out(entries: Sequence[str]) -> list[str] | None:
        return pool_reading.opt_out_verdict(
            held,
            check,
            voltages_reading.READS,
            target=block,
            no_check=listed.why_unchecked(check),
            listed=entries,
            absent="" if held.device_count else voltages_reading.SUBJECT,
            unanswered=held.unanswered,
        )

    verdict = opt_out(())
    if verdict is not None:
        common += verdict
        # An invalid whole-check opt-out is shared. A stale entry beside
        # a valid opt-out still belongs only to its own quantity's row.
        issues = [
            (item, message)
            for item in sorted(known)
            for message in opt_out((item,)) or []
            if message not in common
        ]
    elif held.error:
        common.append(held.error)
        issues = []
    else:
        issues = voltages_reading.known_issues(held, known)

    reports: dict[str, voltages_report_pb2.VoltagesReport] = {}
    for part in _VOLTAGE_PARTS:
        split = voltages_report_pb2.VoltagesReport()
        split.CopyFrom(held)
        for field_name in (
            "supplies",
            "terminals",
            "transients",
            "estimated",
            "junction_diodes",
            "forward_biased",
            "stale_forward_bias",
        ):
            split.ClearField(field_name)
        reports[part] = split
    by_item: dict[str, set[str]] = {}
    by_entry: dict[str, set[str]] = {}
    over_by_item: dict[str, set[str]] = {}
    covers = voltages_reading.coverage(held)
    for field_name in ("supplies", "terminals", "transients"):
        for finding in getattr(held, field_name):
            part = (
                "transients"
                if finding.HasField("transient_figure")
                else "supply"
                if field_name == "supplies"
                else _voltage_part(finding.quantity)
            )
            getattr(reports[part], field_name).append(finding)
            by_item.setdefault(finding.item, set()).add(part)
            # A node can cover several quantities on different rows. Keep
            # its acceptance on each affected row, without making it stale
            # on a row whose findings all meet their figures.
            if finding.over:
                over_by_item.setdefault(finding.item, set()).add(part)
                names = [
                    f"{c.node}: {voltages_reading.cause(finding)}"
                    for c in covers.get(finding.item, [])
                ] or [finding.item]
                for name in names:
                    by_entry.setdefault(name, set()).add(part)
    junctions = reports["junctions"]
    junctions.forward_biased.extend(held.forward_biased)
    junctions.stale_forward_bias.extend(held.stale_forward_bias)
    for statement in held.forward_biased:
        by_item.setdefault(statement.item, set()).add("junctions")
    for name in known:
        if name not in by_entry:
            by_entry[name] = by_item.get(name) or {
                "junctions"
                if (node := voltages_reading.node_entry(name))
                and node[1] != "overshoot"
                else _voltage_part(name.rpartition(": ")[2])
            }
    problems: dict[str, list[str]] = {part: [] for part in _VOLTAGE_PARTS}
    problems["transients"] += own_problems
    for issue in estimate_issues:
        affected = {
            part
            for part, split in reports.items()
            for finding in [*split.terminals, *split.transients]
            if finding.estimate == issue.estimate
            and (
                not issue.figure or voltages_reading.figure_of(finding) == issue.figure
            )
            and (not issue.quantity or finding.quantity == issue.quantity)
        }
        if not affected:
            # Unheld estimates still carry their quantity/class metadata
            # from measurement, even if the check could not run.
            affected = {
                _voltage_part(e.field)
                for e in held.estimated
                if e.estimate == issue.estimate
                and (not issue.figure or e.figure == issue.figure)
            }
        if not affected:
            affected = {
                _voltage_part(e.field)
                for e in held.estimated
                if e.estimate == issue.estimate
            }
        if not affected:
            raise ValueError(f"voltage report has no scope for {issue.estimate}")
        for part in affected:
            problems[part].append(issue.message)
    for item, message in issues:
        for part in by_entry.get(
            item, over_by_item.get(item, by_item.get(item, {"supply"}))
        ):
            problems[part].append(message)
    applicable = set()
    if held.unchecked or held.error or common:
        # Reports that stop before measurement have no quantity inventory.
        # Production callers supply the circuit; a report-only caller can
        # still show the three basic rows when its inventory is unknown.
        applicable = (
            _voltage_inventory(circuit)
            if circuit is not None
            else set(_VOLTAGE_PARTS[:3])
            if held.device_count
            else set()
        )
    if common and not applicable:
        applicable.add("supply")
    if listed.transient_figures:
        applicable.add("transients")
    found = []
    for part, split in reports.items():
        findings = [*split.supplies, *split.terminals, *split.transients]
        estimates_here = {(f.estimate, voltages_reading.figure_of(f)) for f in findings}
        split.estimated.extend(
            e for e in held.estimated if (e.estimate, e.figure) in estimates_here
        )
        row_listed_entries = {
            item: entry
            for item, entry in listed.listed_entries.get(check, {}).items()
            if part in by_entry[item]
        }
        if (
            not findings
            and not split.forward_biased
            and not row_listed_entries
            and part not in applicable
            and not problems[part]
        ):
            found.append(Line(f"Voltages: {part}", "", "", UNLISTED))
            continue
        # The row describes only the evidence it retained. In particular,
        # a Transients row has no DC states, even in a spec with both hooks.
        if not split.terminals:
            split.ClearField("states")
        if not split.transients:
            split.ClearField("activities")
        found.append(
            _voltages_line(
                split,
                replace(
                    listed,
                    listed_entries={check: row_listed_entries},
                ),
                part,
                list(dict.fromkeys([*common, *problems[part]])),
                estimated,
            )
        )
    return found


def _voltages_line(
    report: voltages_report_pb2.VoltagesReport,
    listed: Listed,
    part: str,
    problems: Sequence[str],
    estimated: Mapping[tuple[str, str], float],
) -> Line:
    """One row of the already judged voltage report, with only its own
    findings, estimates, entries and failures."""
    check = voltages_reading.CHECK
    name = f"Voltages: {part}"
    taken = _taken(listed, voltages_estimates_listing.ESTIMATES, report.pdk)
    by = ""
    findings = [*report.supplies, *report.terminals, *report.transients]
    if not report.unchecked and not report.error:
        sources = list(
            dict.fromkeys(
                source
                for finding in findings
                if not finding.estimate and not finding.unchecked
                for source in finding.sources
            )
        )
        if sources:
            by = f"{'; '.join(sources)} ({voltages_reading.KINDS.get(report.kind, 'figures')})"
        if part == "supply":
            evidence = (
                f"the use's highest supply, {report.supply_v:.4g} V, against each class"
            )
        else:
            quantities = list(dict.fromkeys(f.quantity for f in findings))
            evidence = _and([_code(q) for q in quantities])
            hooks = _hooks(report.states, report.activities)
            if hooks:
                evidence += f" at {hooks}, at {report.conditions}"
        if evidence:
            by += (": " if by else "") + evidence
    found = [*report.terminals, *report.transients]
    held_estimates: list[tuple[str, estimated_figure_pb2.EstimatedFigure]] = []
    overridden_estimates: list[tuple[str, estimated_figure_pb2.EstimatedFigure]] = []
    coded: dict[str, str] = {}
    given: list[str] = []
    held_by: dict[str, estimated_figure_pb2.EstimatedFigure] = {}
    for e in report.estimated:
        if e.held:
            held_by.setdefault(e.estimate, e)
    # An override is per class/polarity figure. An estimate can still hold
    # another class on this row, or on another row, at its original figure.
    row_figures = {
        estimate: {
            figure: value
            for figure, value in figures.items()
            if any(
                f.estimate == estimate and voltages_reading.figure_of(f) == figure
                for f in found
            )
        }
        for estimate, figures in taken.figures.items()
    }
    taken = listing.Taken(
        taken.declined,
        {name: why for name, why in taken.overridden.items() if row_figures.get(name)},
        {name: figures for name, figures in row_figures.items() if figures},
    )
    original_taken = listing.Taken(taken.declined, {}, {})
    short = {
        f.estimate
        for f in found
        if f.estimate and f.over and voltages_reading.given_figure(f, taken) is None
    }
    overridden_short = {
        f.estimate
        for f in found
        if f.estimate and f.over and voltages_reading.given_figure(f, taken) is not None
    }

    def quantities_of(
        findings: Sequence[voltages_report_pb2.VoltageFinding], classes: bool
    ) -> tuple[str, str]:
        quantities = list(dict.fromkeys(f.quantity for f in findings))
        label = _and(quantities)
        coded_label = _and([_code(q) for q in quantities])
        if classes:
            names = _and(
                [
                    _code(name)
                    for name in sorted(
                        {voltages_reading.figure_of(f) for f in findings}
                    )
                ]
            )
            label += f" of {names}"
            coded_label += f" of {names}"
        return label, coded_label

    for estimate, e in held_by.items():
        ours = [
            f
            for f in found
            if f.estimate == estimate
            and voltages_reading.given_figure(f, taken) is not None
        ]
        original = [
            f
            for f in found
            if f.estimate == estimate
            and voltages_reading.given_figure(f, taken) is None
        ]
        if original and estimate not in taken.declined:
            label, coded[estimate] = quantities_of(original, bool(ours))
            held_estimates.append((label, e))
            what = f"{coded[estimate]} by {_estimate(e)}"
            by += ("; " if by else "") + what
        if ours:
            label, coded_label = quantities_of(ours, bool(original))
            overridden_estimates.append((label, e))
            what = (
                f"{coded_label} by the block's own figure, in place of {_estimate(e)}"
            )
            by += ("; " if by else "") + what
            figures = {
                figure: limit
                for (name_of, figure), limit in sorted(estimated.items())
                if name_of == estimate and figure in taken.figures[estimate]
            }
            given.append(_given(e, taken, figures, "V"))
    # The block's own figures for its classes' transients that hold an
    # item, and whether one that they hold falls short of them.
    owned = [f for f in report.transients if f.HasField("transient_figure")]
    for device_class in sorted({f.device_class for f in owned}):
        by += (
            f"; the transients of `{device_class}` by the block's own figure, in "
            "place of the figures that hold them at DC"
        )
    own_short = any(not f.transient_figure.met for f in owned)

    def resting(status: str) -> str:
        """What a line rated `status` rests on: the estimates that it holds
        (`_rests_on`), and the block's own figures for its classes'
        transients, of an OK line where they hold an item, of a Not OK one
        where one that they hold falls short."""
        return "; ".join(
            part
            for part in (
                _rests_on(held_estimates, original_taken, status, short),
                _rests_on(overridden_estimates, taken, status, overridden_short),
                _OWN_TRANSIENTS if owned and (status != NOT_OK or own_short) else "",
            )
            if part
        )

    if problems:
        return Line(name, by, _fails(problems), NOT_OK, resting(NOT_OK))
    if report.unchecked:
        return _opted_out(name, check, listed, report.unchecked)
    if not report.device_count:
        return _absent(name, "Circuit inventory: no device", "No device")
    judged = voltages_reading.judged(report)
    met = [
        f for f in judged if f.HasField("transient_figure") and f.transient_figure.met
    ]
    met_ids = {id(f) for f in met}
    held = [
        f
        for f in judged
        if not f.unchecked and not f.stated and f.limit_v and id(f) not in met_ids
    ]
    worst = _worst((f.item, f.ratio, f.over) for f in held)
    parts = []
    if worst:
        limits = {f.limit_v for f in held if f.item in worst.items}
        of = f"{next(iter(limits)):g} V" if len(limits) == 1 else "their figures"
        parts.append(_at_worst(worst, of))
    parts += _own_transients(met)
    # The block's statements of its forward-biased junctions: those that a
    # finding bears out, which the layout marks and rings, and those for
    # which the bench gives no evidence, a shortfall, accepted with its
    # reason where listed.
    stated = sorted({f.item for f in judged if f.stated}, key=_natural)
    if stated:
        parts.append(f"{_named(stated)} stated forward-biased, marked and ringed")
    parts += [
        f"{_code(s.item)} stated forward-biased, for which the bench gives no "
        "evidence" + (f", accepted: {s.known}" if s.known else "")
        for s in report.stale_forward_bias
    ]
    beyond = [
        f
        for f in judged
        if f.HasField("transient_figure") and not f.transient_figure.met
    ]
    if beyond:
        parts.append(
            f"{_named(sorted((f.item for f in beyond), key=_natural))} beyond the "
            "block's own figure for "
            f"{_and(sorted({_code(f.device_class) for f in beyond}))}'s transients"
        )
    parts += _listing(check, listed)
    parts += given
    unchecked: dict[str, list[str]] = {}
    for finding in judged:
        if finding.unchecked and _code(finding.quantity) not in unchecked.get(
            finding.unchecked, []
        ):
            unchecked.setdefault(finding.unchecked, []).append(_code(finding.quantity))
    parts += [
        f"{_and(quantities)} unchecked: {why}" for why, quantities in unchecked.items()
    ]
    if part != "supply":
        parts += _refusals(
            "" if part == "transients" else report.no_operating_point,
            report.no_activity,
        )
    # Rated on what a figure holds: unlisted where none does, as the PDK
    # gives none; Unchecked where the block declines an estimate that held
    # some of it, as it leaves that part out.
    declined = any(e in taken.declined for e in held_by)
    status = (
        NOT_OK
        if any(f.over for f in held) or report.stale_forward_bias
        else UNCHECKED
        if declined
        else OK
        if held or met or stated
        else UNLISTED
    )
    # An estimate's items that the block's own figure for their class's
    # transients holds meet that figure, not the estimate's.
    own_held = {f.estimate for f in met if f.estimate}
    parts += [
        _meeting(e, coded[e.estimate])
        + (
            ", or, in transients, the block's own figure"
            if e.estimate in own_held
            else ""
        )
        for _, e in held_estimates
        if status == NOT_OK and e.estimate not in short
    ]
    return Line(name, by, _join(parts), status, resting(status))


def resistor_currents_line(
    report: resistor_currents_report_pb2.ResistorCurrentsReport,
    block: str,
    listed: Listed,
    check: str = resistor_currents_reading.CHECK,
) -> Line:
    """The resistor current check, or its guideline's beside it, the
    current that the PDK prefers (`check`, its key): each resistor's
    current per µm of its width at the DC states, against the PDK's figure,
    of its kind, and a guideline where the PDK states it so."""
    name = _title(check)
    problems = resistor_currents_reading.judge(
        report,
        block,
        listed.why_unchecked(check),
        listed.entries(check),
        check,
    )
    by = ""
    if report.source and not report.unchecked and not report.error:
        kind = resistor_currents_reading.KINDS.get(report.kind, "figures")
        by = f"{_qualified(report.source, report.guideline)} ({kind})"
        if report.states and report.conditions:
            by += (
                f": each resistor's current per µm of its width at "
                f"{_hooks(report.states, [])}, at {report.conditions}"
            )
    if problems:
        return _failing(name, by, problems)
    if report.unchecked:
        return _opted_out(name, check, listed, report.unchecked)
    if not report.resistor_count:
        return _absent(name, "Circuit inventory: no resistor", "No resistors")
    if not report.resistors and not report.transients:
        return Line(name, by, "No resistors", OK)
    held = [f for f in report.resistors if not f.unchecked and f.limit_ma_per_um]
    worst = _worst((f.item, f.ratio, f.over) for f in held)
    parts = []
    if worst:
        limits = {f.limit_ma_per_um for f in held if f.item in worst.items}
        of = (
            f"{next(iter(limits)):g} mA per µm" if len(limits) == 1 else "their figures"
        )
        parts.append(_at_worst(worst, of))
    parts += _listing(check, listed)
    unchecked: dict[str, list[str]] = {}
    for finding in report.resistors:
        if finding.unchecked:
            unchecked.setdefault(finding.unchecked, []).append(_code(finding.item))
    parts += [f"{_and(items)} unchecked: {why}" for why, items in unchecked.items()]
    if report.activities:
        parts.append(
            f"Over {_hooks([], report.activities)}, unchecked: "
            f"{report.transients_unchecked}"
        )
    parts += _refusals(report.no_operating_point, "")
    # Rated on what a figure holds, at the DC states: unlisted where none
    # does, as the PDK gives none. Where no DC state was read, as the spec
    # refuses them, no figure
    # holds the activities' currents either (`transients_unchecked`), but
    # the block could declare one: unchecked, as the block's.
    status = UNCHECKED
    if any(f.over for f in held):
        status = NOT_OK
    elif held:
        status = OK
    elif report.resistors:
        status = UNLISTED
    return Line(name, by, _join(parts), status)


def poly_currents_line(
    report: poly_currents_report_pb2.PolyCurrentsReport,
    block: str,
    listed: Listed,
    check: str = poly_currents_reading.CHECK,
) -> Line:
    """The poly current check, or its guideline's beside it, narrow poly
    (`check`, its key): each net's runs of poly that carry a DC current at
    the DC states, against the PDK's figures, the most current per µm of a
    run's width, or the least width of a run whose DC drop is critical, as
    a least's ratios are, below 1 where it falls short; and a guideline
    where the PDK states it so. Where a figure is Ledare's estimate, which
    the report names, the rating is against it, what checked the block is
    the estimate, and the block's decline or its own figure is as its test
    takes it (`poly_currents_reading.as_taken`): declined, the line is
    Unchecked."""
    name = _title(check)
    narrow = check == poly_currents_reading.NARROW
    listing_of = (
        narrow_poly_estimates_listing if narrow else poly_currents_estimates_listing
    )
    taken = _taken(listed, listing_of.ESTIMATES, report.pdk)
    estimated = list(report.estimated)
    # Each estimate's own figure, in the unit in which a block gives its
    # own, before the test holds the nets to the block's.
    limit = report.nets[0].limit if report.nets else 0.0
    own = {
        e.estimate: (
            (report.drop_limit_mv, "mV")
            if e.field == poly_currents_reading.DROP_FIELD
            else (limit / (report.least_um or 1), "times the least")
            if narrow
            else (limit, "mA per µm")
        )
        for e in estimated
    }
    problems = poly_currents_reading.judge(
        report,
        block,
        listed.why_unchecked(check),
        listed.entries(check),
        check,
        taken,
    )
    by = ""
    given: list[str] = []
    if report.source and not report.unchecked and not report.error:
        by = _qualified(report.source, report.guideline)
        if estimated:
            words = []
            for found in estimated:
                said = _estimate(found)
                if found.estimate in taken.overridden and found.held:
                    said = f"the block's own figure, in place of {said}"
                    figure, unit = own[found.estimate]
                    given.append(_given(found, taken, {"": figure}, unit))
                words.append(said)
            by = "; ".join(words)
            by = by[0].upper() + by[1:]
        if report.states and report.conditions:
            what = (
                "each run of poly that carries a DC current, by its narrowest "
                f"width where its DC drop is {report.drop_limit_mv:g} mV or more"
                if narrow
                else "each run of poly's current per µm of its width"
            )
            by += f": {what}, at {_hooks(report.states, [])}, at {report.conditions}"
    # Narrow poly's two estimates, of the width and of the drop, each by
    # what it holds.
    drop = poly_currents_reading.DROP_FIELD
    held = [
        (
            ("the drop" if found.field == drop else "the width") if narrow else "",
            found,
        )
        for found in estimated
    ]
    # Every estimate holds every net, so each rests on what falls short.
    short = (
        {e.estimate for e in estimated} if any(n.over for n in report.nets) else set()
    )
    if problems:
        return Line(
            name, by, _fails(problems), NOT_OK, _rests_on(held, taken, NOT_OK, short)
        )
    if report.unchecked:
        return _opted_out(name, check, listed, report.unchecked)
    if not report.poly_shapes:
        return _absent(name, "Flattened layout: no poly", "No poly")
    declined = [e for e in estimated if e.estimate in taken.declined]
    if declined:
        return Line(name, by, _declined(declined[0], taken), UNCHECKED)
    parts = []
    critical = [n for n in report.nets if n.ratio > 0] if narrow else report.nets
    if critical:
        if narrow:
            top = ratio(min(1 / n.ratio for n in critical))
            at = sorted(
                (n.item for n in critical if ratio(1 / n.ratio) == top),
                key=_natural,
            )
            limits_at = {n.limit for n in critical if n.item in at}
            of = (
                f"at least {next(iter(limits_at)):.3g} µm"
                if len(limits_at) == 1
                else "their figures"
            )
            parts.append(_at_worst(Worst(top, at), of))
        else:
            worst = _worst((n.item, n.ratio, n.over) for n in report.nets)
            if worst:
                limits_at = {n.limit for n in report.nets if n.item in worst.items}
                of = (
                    f"{next(iter(limits_at)):g} mA per µm"
                    if len(limits_at) == 1
                    else "their figures"
                )
                parts.append(_at_worst(worst, of))
    elif report.nets:
        parts.append(
            f"No run of poly whose DC drop is {report.drop_limit_mv:g} mV or more"
        )
    elif report.states:
        parts.append("No run of poly carries a DC current")
    parts += _listing(check, listed, least=narrow)
    parts += given
    if report.activities:
        parts.append(
            f"Over {_hooks([], report.activities)}, unchecked: "
            f"{report.activities_unchecked}"
        )
    parts += _refusals(report.no_operating_point, "")
    # Rated on what the figures hold, at the DC states; where no DC state
    # was read, as the spec refuses them, unchecked, as the block could
    # declare one.
    status = UNCHECKED
    if any(n.over for n in report.nets):
        status = NOT_OK
    elif report.states:
        status = OK
    return Line(name, by, _join(parts), status, _rests_on(held, taken, status, short))


def hot_carriers_line(
    report: hot_carriers_report_pb2.HotCarriersReport,
    block: str,
    listed: Listed,
) -> Line:
    """The hot carrier check, a guideline: each MOSFET at its class's least
    length that conducts at a |V_DS| above a fraction of its class's most,
    each NMOS at it that does so each way, and each that the block states
    aging-critical, at the DC states and over the activities, against
    Ledare's estimates of the figures, which the report names, so that what
    checked the block is the estimates, and the block's decline or its own
    figure is as its test takes it (`hot_carriers_reading.as_taken`):
    declined, the line is Unchecked. It names the devices that the block
    states, or says that it states none, as the speed-critical fanout's
    line does of its nets (`_NONE_HELD`): a statement's absence leaves the
    rest of the line's rating."""
    check = hot_carriers_reading.CHECK
    name = _title(check)
    taken = _taken(listed, hot_carriers_estimates_listing.ESTIMATES, report.pdk)
    estimated = list(report.estimated)
    current = hot_carriers_reading.CURRENT_FIELD
    # Each estimate's own figure, in the unit in which a block gives its
    # own, before the test holds the findings to the block's.
    own = {
        e.estimate: (
            (report.na_per_square, "nA a square")
            if e.field == current
            else (report.fraction, "of the most V_DS")
        )
        for e in estimated
    }
    problems = hot_carriers_reading.judge(
        report,
        block,
        listed.why_unchecked(check),
        listed.entries(check),
        taken,
    )
    by = ""
    given: list[str] = []
    if report.source and not report.unchecked and not report.error:
        by = _qualified(report.source, report.guideline)
        if estimated:
            words = []
            for found in estimated:
                said = _estimate(found)
                if found.estimate in taken.overridden and found.held:
                    said = f"the block's own figure, in place of {said}"
                    figure, unit = own[found.estimate]
                    given.append(_given(found, taken, {"": figure}, unit))
                words.append(said)
            by = "; ".join(words)
            by = by[0].upper() + by[1:]
        if report.conditions:
            by += (
                ": each MOSFET at its class's least length, at "
                f"{_hooks(report.states, report.activities)}, at {report.conditions}"
            )
    held = [
        ("the current" if found.field == current else "the fraction", found)
        for found in estimated
    ]
    measured = [f for f in hot_carriers_reading.findings(report) if not f.unchecked]
    # Every estimate holds every finding, so each rests on what falls
    # short.
    short = {e.estimate for e in estimated} if any(f.over for f in measured) else set()
    if problems:
        return Line(
            name, by, _fails(problems), NOT_OK, _rests_on(held, taken, NOT_OK, short)
        )
    if report.unchecked:
        return _opted_out(name, check, listed, report.unchecked)
    if not report.mosfets:
        return _absent(name, "Circuit inventory: no MOSFET", "No MOSFET")
    declined = [e for e in estimated if e.estimate in taken.declined]
    if declined:
        return Line(name, by, _declined(declined[0], taken), UNCHECKED)
    parts = []
    worst = _worst((f.item, f.ratio, f.over) for f in measured)
    if worst:
        parts.append(
            _at_worst(
                worst,
                f"its figure, {hot_carriers_reading.applied(report)[0]:g} of its "
                "class's most V_DS",
            )
        )
    elif report.mosfets:
        parts.append(f"No MOSFET at its class's least length: {report.longer} longer")
    else:
        parts.append("No MOSFET")
    if report.mosfets:
        parts.append(_aging_critical(report))
    parts += _listing(check, listed)
    parts += given
    # Rated on what the figures hold; where no MOSFET is at its least
    # length, OK, as nothing is at risk.
    status = NOT_OK if any(f.over for f in measured) else OK
    return Line(name, by, _join(parts), status, _rests_on(held, taken, status, short))


def diode_bias_line(
    report: diode_bias_report_pb2.DiodeBiasReport, block: str, listed: Listed
) -> Line:
    """The diode bias check, a rule: each diode's forward bias at the DC
    states and over the activities, against the voltage check's figure of
    its junction, the PDK's or, where it gives none, Ledare's estimate,
    which the report names, as the block takes it
    (`diode_bias_reading.as_taken`): rated against the estimate where the
    line is OK or a diode that it holds falls short. A diode over its
    figure fails it, and a decline of the estimate, as no block accepts
    either. A block without a diode is OK, as nothing is at risk."""
    check = diode_bias_reading.CHECK
    name = _title(check)
    # Each estimate's own figure of a junction, before the test holds the
    # diodes to the block's.
    estimated = {
        (f.estimate, f.junction): f.limit_v
        for f in report.findings
        if f.estimate and not f.unchecked
    }
    taken = _taken(listed, voltages_estimates_listing.ESTIMATES, report.pdk)
    problems = diode_bias_reading.judge(
        report,
        block,
        listed.why_unchecked(check),
        listed.entries(check),
        taken,
    )
    by = ""
    given: list[str] = []
    held: list[tuple[str, estimated_figure_pb2.EstimatedFigure]] = []
    if report.source and not report.unchecked and not report.error:
        figures = (
            f"{report.figures_source} "
            f"({voltages_reading.KINDS.get(report.kind, 'figures')})"
        )
        for e in report.estimated:
            held.append(("", e))
            if e.estimate in taken.overridden:
                figures = f"the block's own figure, in place of {_estimate(e)}"
                own = {
                    junction: limit
                    for (of, junction), limit in sorted(estimated.items())
                    if of == e.estimate
                    and junction in taken.figures.get(e.estimate, {})
                }
                given.append(_given(e, taken, own, "V"))
            else:
                figures = _estimate(e)
        by = (
            f"{_qualified(report.source, report.guideline)}: each diode's anode at "
            f"most its junction's forward bias above its cathode, by {figures}, "
            f"which no block may exceed ({_code(report.rule)})"
        )
        if report.diodes and report.conditions:
            by += (
                f"; at {_hooks(report.states, report.activities)}, at "
                f"{report.conditions}"
            )
    short = {f.estimate for f in report.findings if f.estimate and f.over}
    if problems:
        return Line(
            name, by, _fails(problems), NOT_OK, _rests_on(held, taken, NOT_OK, short)
        )
    if report.unchecked:
        return _opted_out(name, check, listed, report.unchecked)
    if not report.diodes:
        return _absent(name, "Circuit inventory: no diode", "No diode")
    measured = [f for f in report.findings if not f.unchecked]
    parts = []
    worst = _worst((f.item, f.ratio, f.over) for f in measured)
    if worst:
        limits = {f.limit_v for f in measured if f.item in worst.items}
        of = f"{next(iter(limits)):g} V" if len(limits) == 1 else "their figures"
        parts.append(_at_worst(worst, of))
    parts += given
    unchecked = list(dict.fromkeys(f.unchecked for f in report.findings if f.unchecked))
    parts += [f"Unchecked: {why}" for why in unchecked]
    status = NOT_OK if any(f.over for f in measured) else OK if measured else UNCHECKED
    return Line(name, by, _join(parts), status, _rests_on(held, taken, status, short))


def _aging_critical(report: hot_carriers_report_pb2.HotCarriersReport) -> str:
    """The devices that the block states aging-critical, and those of them
    longer than their classes' least, which the check doesn't hold, named
    apart, as no finding of them shows that they went unmeasured; or that
    it states none."""
    if not report.aging_critical:
        return "No device stated aging-critical"
    held = {device.device for device in report.devices}
    text = f"Stated aging-critical: {_and([_code(i) for i in report.aging_critical])}"
    longer = [_code(item) for item in report.aging_critical if item not in held]
    if not longer:
        return text
    verb, whose = (
        ("is", "its class's") if len(longer) == 1 else ("are", "their classes'")
    )
    return (
        f"{text}; {_and(longer)} {verb} longer than {whose} least, which the "
        "check doesn't hold"
    )


def high_voltage_wells_line(
    report: high_voltage_wells_report_pb2.HighVoltageWellsReport,
    block: str,
    listed: Listed,
) -> Line:
    """The high-voltage wells' check: each net that a well is on, at the
    supply that the PDK's rule states, against the rule, and the marker
    over its wells."""
    check = high_voltage_wells_reading.CHECK
    name = _title(check)
    problems = high_voltage_wells_reading.judge(
        report,
        block,
        listed.why_unchecked(check),
        listed.entries(check),
    )
    rule = report.rule
    above = value_in(rule.above, "V") if rule.HasField("above") else 0.0
    by = ""
    if report.source and not report.unchecked and not report.error:
        by = (
            f"{report.source}: every {_code(rule.well)} on a net above "
            f"{above:g} V covered by {_code(rule.marker)}"
        )
        if report.wells and report.conditions:
            by += (
                f"; at {_hooks(report.states, report.activities)}, at "
                f"{report.conditions}"
            )
    if problems:
        return _failing(name, by, problems)
    if report.unchecked:
        return _opted_out(name, check, listed, report.unchecked)
    if not report.well_count:
        return _absent(
            name, f"Flattened layout: no {_code(_WELL)}", f"No {_code(_WELL)}"
        )
    if not report.wells:
        return Line(name, by, f"No {_code(rule.well)}", OK)
    high = [f.item for f in report.wells if f.high]
    covered = [f.item for f in report.wells if f.high and not f.falls_short]
    parts = [
        f"No {_code(rule.well)} on a net above {above:g} V"
        if not high
        else f"Every {_code(rule.well)} on a net above {above:g} V "
        f"covered: {_and([_code(net) for net in covered])}"
        if covered
        else ""
    ]
    parts += _listing(check, listed)
    short = any(f.falls_short for f in report.wells)
    return Line(name, by, _join(parts), NOT_OK if short else OK)


def spec_line(
    before: Sequence[spec_report_pb2.SpecReport],
    after: Sequence[spec_report_pb2.SpecReport],
    listed: Listed,
    layout: bool,
) -> Line:
    """The spec: its requirements before layout and after it, at their
    conditions, as the spec tests hold them, and the supplies that its
    tests state above what the PDK's voltage figures allow; after its
    rating, what its results rest on that the PDK doesn't publish, the
    mismatches of Ledare's choosing (`_resting`), then what each run's
    netlist rests on or leaves out, "before layout, without the PDK's
    stress from the diffusion's length; after layout, with Ledare's rough
    estimate of the diffusion's resistance where ...". Of a block whose
    spec checks leave tests out (`unsimulated`), which says why, and that
    leaving them out marks it unfinished, Unchecked, as the block leaves
    them unchecked, unless it is Not OK."""
    by = "Its requirements, " + (
        "before and after layout, at their conditions"
        if layout
        else "before layout, at their conditions: it has no layout"
    )
    checks = [("before layout", before, {})]
    if layout:
        checks.append(
            (
                "after layout",
                after,
                spec_reading.expectations_of(listed.entries(_POSTLAYOUT)),
            )
        )
    problems: list[str] = []
    merged: list[spec_report_pb2.SpecReport] = []
    for when, reports, known in checks:
        combined = spec_reading.merge(reports)
        if len(combined) != 1:
            raise ValueError(
                f"the spec's reports {when} are of {len(combined)} checks, not one"
            )
        (report,) = combined
        summarize(report)
        merged.append(report)
        found = spec_reading.problems(report, known)
        if not report.measurements and not report.errors:
            found.append("the reports record no evaluation")
        problems += [f"{when}, {problem}" for problem in found]
    # The mismatches of Ledare's choosing that its Monte Carlo tests rest
    # on, before layout and after it, each once: in the result by what it
    # says, its tests too, and after the rating by what it is, also where
    # the spec fails.
    chosen = {
        _chosen(found, listed): found for report in merged for found in report.chosen
    }
    # And what each run's netlist rests on, before or after layout: the
    # extraction's estimate of the transistors' nrs and nrd, and Ledare's
    # estimate of a finger's stress where the models leave it out; before
    # layout, the stress that a schematic's transistors lack, the models'
    # or Ledare's estimate's (`SpecReport.resting`). A run's words follow
    # its "before layout" or "after layout" once, joined by "and".
    netlist = [
        f"{when}, {' and '.join(report.resting)}"
        for (when, _, _), report in zip(checks, merged, strict=True)
        if report.resting
    ]
    resting = "; ".join(
        part for part in (_resting(list(chosen.values())), *netlist) if part
    )
    if problems:
        return Line("Spec", by, _fails(problems), NOT_OK, resting)
    count = len(merged[0].expectations)
    every = f"All {count} expectations" if count != 1 else "Its expectation"
    entries = listed.entries(_POSTLAYOUT)
    if not layout:
        lead = f"{every} met"
    elif entries:
        lead = f"{every} met before layout, and after it all but those that it accepts"
    else:
        lead = f"{every} met, before and after layout"
    left_out = listed.left_out()
    parts = [
        lead,
        *_listing(_POSTLAYOUT, listed),
        *spec_reading.describe_unsimulated(left_out),
        *(
            ["Leaving them out marks the block unfinished: no other block can use it"]
            if left_out
            else []
        ),
    ]
    cap = merged[0].supply_cap
    if cap.capped:
        tests = [_code(test.test.removeprefix("test_")) for test in cap.capped]
        stated = max(scale for test in cap.capped for scale in test.stated)
        parts.append(
            f"{_and(tests)} {'state' if len(tests) > 1 else 'states'} up to "
            f"{stated:g} of the nominal supply, simulated at {cap.scale:.4g} of it, "
            f"{cap.highest:.4g} V, the highest that the PDK's voltage figures allow"
        )
    parts += list(chosen)
    # What the block declines or scales of Ledare's estimates of a finger's
    # stress, which its extracted fingers take, with its reason, each once.
    parts += list(
        dict.fromkeys(
            _stressed(found, listed)
            for report in merged
            for found in report.stressed
            if found.declined or found.own_scale
        )
    )
    # A listed shortfall after layout is an issue that the block accepts;
    # tests that its checks leave out, a part that it leaves unchecked.
    status = NOT_OK if entries else UNCHECKED if left_out else OK
    return Line("Spec", by, _join(parts), status, resting)


def _resting(chosen: Sequence[spec_report_pb2.ChosenMismatch]) -> str:
    """What the spec's results rest on that the PDK doesn't publish, after
    its rating, each once: "with Ledare's estimated resistor mismatch and
    the `mim` mismatch that Ledare reads from the PDK's documented
    matching"; then each figure that the block gives in place of an
    estimate, a clause of its own, "with the block's own resistor
    mismatch, in place of Ledare's estimate"; then what they would rest on
    but for the block's decline, "without Ledare's estimated resistor
    mismatch"; joined by semicolons; "" for none."""

    def words(found: Sequence[spec_report_pb2.ChosenMismatch]) -> list[str]:
        return list(dict.fromkeys(map(spec_reading.resting, found)))

    dealt = [c for c in chosen if not c.declined and not c.own_percent_um]
    plain = [word.removeprefix("with ") for word in words(dealt)]
    groups = [f"with {_and(plain)}"] if plain else []
    groups += words([c for c in chosen if c.own_percent_um])
    declined = [
        word.removeprefix("without ")
        for word in words([c for c in chosen if c.declined])
    ]
    if declined:
        groups.append(f"without {_and(declined)}")
    return "; ".join(groups)


def _chosen(chosen: spec_report_pb2.ChosenMismatch, listed: Listed) -> str:
    """A mismatch of Ledare's choosing that the spec's Monte Carlo tests
    rest on, as the spec's line says it: "Its Monte Carlo tests vary
    `poly_high` by Ledare's estimate, 3.47 % µm, from another PDK's
    figure, SKY130's res_high_po and res_xhigh_po, as <what the PDK
    publishes of it>: `offset`"; where the block gives its own figure in
    its place, "... vary `poly_high` by the block's own figure, 2.5 % µm,
    in place of Ledare's estimate, 3.47 % µm, from ...: `offset`. Its
    BUILD.bazel gives that figure: <why>"; where it declines it, "... leave
    `poly_high` at nominal, declining Ledare's estimate, ...: `offset`. Its
    BUILD.bazel declines it: <why>", with the reason that the block's
    BUILD.bazel gives (`listed.estimates`)."""
    tests = _and([_code(test.removeprefix("test_")) for test in chosen.tests])
    figure = f"{chosen.coefficient_percent_um:g} % µm"
    if not chosen.estimate:
        by = (
            f"the mismatch that Ledare reads from the PDK's documented matching, "
            f"{figure}, as the PDK's models draw none"
        )
        return (
            f"Its Monte Carlo tests vary {_code(chosen.device_class)} by {by}: {tests}"
        )
    estimate = (
        f"{chosen.firmness}, {figure}, from {chosen.basis}, {chosen.source}, "
        f"as {chosen.missing}"
    )
    device = _code(chosen.device_class)
    if chosen.declined:
        does = f"leave {device} at nominal, declining {estimate}"
        call = "declines it"
    elif chosen.own_percent_um:
        does = (
            f"vary {device} by the block's own figure, "
            f"{chosen.own_percent_um:g} % µm, in place of {estimate}"
        )
        call = "gives that figure"
    else:
        return f"Its Monte Carlo tests vary {device} by {estimate}: {tests}"
    why = listed.estimates.get(chosen.estimate, "")
    reason = f"Its BUILD.bazel {call}" + (f": {why}" if why else "")
    if not chosen.tests:
        return f"No Monte Carlo test's samples have a unit of {device}. {reason}"
    return f"Its Monte Carlo tests {does}: {tests}. {reason}"


def _stressed(chosen: spec_report_pb2.ChosenStress, listed: Listed) -> str:
    """What a block declines or scales of one of Ledare's estimates of a
    finger's stress, as the spec's line says it, with the reason that its
    BUILD.bazel gives (`listed.estimates`): "After layout its 6 extracted
    fingers are left without Ledare's rough estimate of the diffusion's
    stress, from another PDK's figure, SKY130's coefficients, as <what the
    PDK publishes of it>. Its BUILD.bazel declines it: <why>"; or "... take
    the block's own scale, 0.5 times the coefficients of Ledare's rough
    estimate ... Its BUILD.bazel gives that scale: <why>"."""
    estimate = (
        f"{chosen.firmness} of the {chosen.phrase}, from {chosen.basis}, "
        f"{chosen.source}, as {chosen.missing}"
    )
    one = chosen.fingers == 1
    fingers = f"its {chosen.fingers} extracted finger{'' if one else 's'}"
    if one:
        fingers = "its extracted finger"
    if chosen.declined:
        does = f"{fingers} {'is' if one else 'are'} left without {estimate}"
        call = "declines it"
    else:
        does = (
            f"{fingers} {'takes' if one else 'take'} the block's own scale, "
            f"{chosen.own_scale:g} times the coefficients of {estimate}"
        )
        call = "gives that scale"
    why = listed.estimates.get(chosen.estimate, "")
    reason = f"Its BUILD.bazel {call}" + (f": {why}" if why else "")
    if not chosen.fingers:
        return (
            f"No extracted finger is of the classes of {chosen.firmness} of the "
            f"{chosen.phrase}. {reason}"
        )
    return f"After layout {does}. {reason}"


def _unanswered_line(
    hazard: str,
    answer: Any,
    own: Line | None,
    listed: Listed,
    pdk: str,
) -> Line:
    """A hazard that the PDK answers as unchecked: its reason alone,
    Unlisted, whatever the block lists in `unchecked`, unless the test
    that reads the hazard fails, so that a listing can't hide behind it: the
    line of its report's own, `own`, where it has one, by its test's
    verdict; else an entry that the block lists for it, which every test
    refuses where nothing measures it."""
    if own is not None and own.result.startswith("Fails: "):
        return own
    entries = listed.entries(hazard)
    if entries:
        return _failing(
            _title(hazard),
            "",
            [
                f"known_violations lists {', '.join(sorted(entries))} for "
                f"{hazard}, which {pdk} answers unchecked: "
                f"{answer.unchecked.reason}"
            ],
        )
    return Line(_title(hazard), "", answer.unchecked.reason, UNLISTED)


def _holds(kind: holds_pb2.Holds) -> str:
    """How a spec states, with a limit, that it holds the guidelines of
    `kind`, as the lines name it: "`holds=RESISTOR_SIZE`"."""
    return _code(f"holds={holds_pb2.Holds.Name(kind)}")


def _holding(
    kind: holds_pb2.Holds,
    checked: Sequence[tuple[str, spec_report_pb2.SpecReport]],
) -> tuple[set[tuple[str, str]], list[str]]:
    """The expectations, by their tests and labels, whose limits hold the
    guidelines of `kind`, as their measurements in the reports of `checked`
    record what the spec states (`expect`'s `holds`), never by their labels,
    which name what they measure: those that state it at every evaluation,
    before and after layout and at every condition, as `expect` refuses
    `RESISTOR_SIZE` on what isn't a spread's bound and `SUPPLY_WIRING` on a
    value in another unit than V, so that the table trusts them. And what
    keeps the others that state it from holding: each that states it at
    only some of its evaluations, which holds nothing, as a pass where it
    doesn't state it would read as holding, by when it states it."""
    stated: dict[tuple[str, str], dict[str, set[int]]] = {}
    for when, report in checked:
        for measurement in report.measurements:
            key = (measurement.test, measurement.label)
            stated.setdefault(key, {}).setdefault(when, set()).add(measurement.holds)
    holding: set[tuple[str, str]] = set()
    mixed: list[str] = []
    for key, stages in sorted(stated.items()):
        kinds = set().union(*stages.values())
        if kinds == {kind}:
            holding.add(key)
        elif kind in kinds:
            where = [
                f"{when}, "
                + (
                    "at every one"
                    if found == {kind}
                    else "at some"
                    if kind in found
                    else "at none"
                )
                for when, found in stages.items()
            ]
            mixed.append(
                f"{_code(spec_reading.item(*key))} states {_holds(kind)} at only "
                f"some of its evaluations ({'; '.join(where)}), so it holds "
                "nothing: a spec states it with every evaluation of the limit"
            )
    return holding, mixed


# The spec's checks, before and after layout, as `spec_held_lines` names
# their reports.
_BEFORE = "before layout"
_AFTER = "after layout"


def _resistors(package: circuit_pb2.Package) -> dict[str, str]:
    """The classes of the resistors of the circuit `package`, its top module
    the block's, and of the modules that it places, at every level, each
    with its cell, in the order of the classes' names. A module of SPICE
    text, whose devices no check of the circuit sees, has none here: the
    device sizes' check fails on it."""
    modules = {module.name: module for module in package.modules}
    found: dict[str, str] = {}

    def walk(name: str) -> None:
        module = modules[name]
        if module.WhichOneof("body") != "netlist":
            return
        for device in module.netlist.devices:
            if device.WhichOneof("kind") == "pdk_resistor":
                found[device.pdk_resistor.device_class] = device.pdk_resistor.cell
        for instance in module.netlist.instances:
            walk(instance.module)

    walk(package.top)
    return dict(sorted(found.items()))


def _supplies(package: circuit_pb2.Package) -> list[str]:
    """The ports of supply or ground of the circuit `package`'s top module,
    the block's, in its order."""
    roles = (circuit_pb2.Port.SUPPLY, circuit_pb2.Port.GROUND)
    (top,) = [module for module in package.modules if module.name == package.top]
    return [port.name for port in top.ports if port.role in roles]


def _incomplete(
    holding: Collection[tuple[str, str]],
    checked: Sequence[tuple[str, spec_report_pb2.SpecReport]],
    stages: Sequence[str],
) -> tuple[list[str], list[str]]:
    """What keeps the expectations `holding`, by their tests and labels,
    from holding at each of `stages`, by the reports of `checked`: each
    error of their tests there, at its condition, which fails the spec as
    it fails its test, a test that raised or made no expectation at a
    condition among them; and each expectation that a stage doesn't
    evaluate, of which no report says why."""
    tests = {test for test, _ in holding}
    errors: list[str] = []
    missing: list[str] = []
    for stage in stages:
        reports = [report for when, report in checked if when == stage]
        evaluated = {
            (summary.test, summary.label)
            for report in reports
            for summary in report.expectations
        }
        for error in (e for report in reports for e in report.errors):
            if error.test not in tests:
                continue
            where = (
                f" [{spec_reading.describe_condition(error.condition)}]"
                if error.HasField("condition")
                else ""
            )
            errors.append(
                f"{_code(error.test.removeprefix('test_'))}{where} errs {stage}: "
                f"{error.message}"
            )
        missing += [
            f"{_code(spec_reading.item(*key))} isn't evaluated {stage}"
            for key in sorted(set(holding) - evaluated)
        ]
    return errors, missing


def _short(
    holding: Collection[tuple[str, str]],
    checked: Sequence[tuple[str, spec_report_pb2.SpecReport]],
    listed: Listed,
) -> list[str]:
    """Each expectation of `holding`, by its test and label, that falls short
    in a report of `checked`, each by when it was checked, as an item, with
    why the block accepts it where its exceptions file lists it after layout."""
    known = spec_reading.expectations_of(listed.entries(_POSTLAYOUT))
    found = []
    for when, report in checked:
        after = report.netlist == spec_report_pb2.SpecReport.EXTRACTED
        for summary in report.expectations:
            key = (summary.test, summary.label)
            if key not in holding or summary.passed:
                continue
            why = known.get(key, "") if after else ""
            found.append(
                f"{_code(spec_reading.item(*key))} falls short {when}"
                + (f", which its exceptions file accepts: {why}" if why else "")
            )
    return found


def _held_by(keys: Iterable[tuple[str, str]]) -> str:
    """Expectations, by their tests and labels, as items: "`ratio_spread:
    ratio_3sigma`"."""
    return _and([_code(spec_reading.item(*key)) for key in sorted(keys)])


def _resistor_size_line(
    guideline: signoff_pb2.SpecHeldGuideline,
    classes: Mapping[str, str],
    descriptor: pdk_pb2.Pdk,
    checked: Sequence[tuple[str, spec_report_pb2.SpecReport]],
    listed: Listed,
) -> Line:
    """`guideline`'s line, of a block whose resistors are of `classes`, each
    with its cell, by the spec's reports, `checked`: held by each limit that
    states `holds=RESISTOR_SIZE`, saying that the spread that it bounds is
    the one that its resistors' mismatch gives what its use requires, which
    `expect` refuses on what isn't a spread's bound, and whose test's
    samples vary a class: those that the reports' `chosen` names where
    Ledare deals the class's mismatch, and every test where the PDK's models
    draw it (`descriptor`'s `mismatch_cells`). A class is unheld where no
    such limit varies it, as of a spec without Monte Carlo tests, whose
    reports' `chosen` names no estimate that no test deals, and where the
    block declines Ledare's estimate of it; a limit that holds it, at each
    stage, before and after layout, is complete there, evaluated without an
    error of its test, or the line says why it isn't."""
    title, basis = guideline.title, "guideline"
    by = (
        f"Its spec's limits that state {_holds(guideline.holds)}, on a spread "
        "of Monte Carlo samples that vary its resistors, before and after "
        "layout; "
        f"{guideline.source}, a guideline; for {_purposes(guideline.purposes)}"
    )
    left_out = listed.left_out()
    if "monte_carlo" in left_out:
        unsimulated = {"monte_carlo": left_out["monte_carlo"]}
        return Line(
            title,
            by,
            _join(spec_reading.describe_unsimulated(unsimulated)),
            UNCHECKED,
            basis=basis,
        )
    reports = [report for _, report in checked]
    chosen = {found.cell: found for report in reports for found in report.chosen}
    drawn = {cell.cell for cell in descriptor.simulation.mismatch_cells}
    spreads, mixed = _holding(guideline.holds, checked)
    holding: dict[str, set[tuple[str, str]]] = {}
    declined: list[spec_report_pb2.ChosenMismatch] = []
    for device_class, cell in classes.items():
        found = chosen.get(cell)
        if found is not None and found.declined:
            declined.append(found)
            continue
        # The tests whose samples vary it: every one where the models draw
        # its mismatch, else those that deal Ledare's, which `chosen` names.
        tests = set(found.tests) if found is not None else set()
        holding[device_class] = {
            key for key in spreads if cell in drawn or key[0] in tests
        }
    held = set().union(*holding.values())
    errors, missing = _incomplete(held, checked, (_BEFORE, _AFTER))
    # What a limit that holds a class rests on, and what the block declines.
    resting = _resting(
        [
            chosen[cell]
            for device_class, cell in classes.items()
            if cell in chosen and (holding.get(device_class) or chosen[cell].declined)
        ]
    )
    short = mixed + _short(held, checked, listed) + errors
    if short:
        return Line(title, by, _join(short), NOT_FOLLOWED, resting, basis)
    by_keys: dict[tuple[tuple[str, str], ...], list[str]] = {}
    for device_class, keys in holding.items():
        by_keys.setdefault(tuple(sorted(keys)), []).append(_code(device_class))
    empty = by_keys.pop((), [])
    parts = [
        f"Held by {_held_by(keys)}, a spread of Monte Carlo samples that vary "
        f"{_and(names)}"
        for keys, names in by_keys.items()
    ]
    parts += missing
    if empty:
        parts.append(
            f"Its spec states no limit with {_holds(guideline.holds)} on a "
            f"spread of Monte Carlo samples that vary {_and(empty)}: it could "
            "state one of the spread that their mismatch gives what its use "
            "requires, as a divider's of its ratio"
        )
    if spreads - held:
        parts.append(f"{_held_by(spreads - held)} varies none of its resistors")
    for found in declined:
        why = listed.estimates.get(found.estimate, "")
        parts.append(
            f"Its Monte Carlo tests leave {_code(found.device_class)} at nominal, "
            f"as its BUILD.bazel declines {found.firmness}"
            + (f": {why}" if why else "")
        )
    status = UNCHECKED if empty or declined or missing else OK
    return Line(title, by, _join(parts), status, resting, basis)


def _supply_wiring_line(
    guideline: signoff_pb2.SpecHeldGuideline,
    ports: Sequence[str],
    checked: Sequence[tuple[str, spec_report_pb2.SpecReport]],
    listed: Listed,
) -> Line:
    """`guideline`'s line, of a block whose ports of supply or ground are
    `ports`, by the spec's reports, `checked`: held by each limit that
    states `holds=SUPPLY_WIRING`, after layout, which simulates the wiring's
    extracted resistance, where it is complete there, evaluated without an
    error of its test at any condition, or the line says why it isn't."""
    title, basis = guideline.title, "guideline"
    by = (
        f"Its spec's limit, after layout, that states {_holds(guideline.holds)}, "
        "on a drop of its supply or ground from port to port, which its "
        f"wiring's extracted resistance adds to; {guideline.source}, a "
        "guideline; for "
        f"{_purposes(guideline.purposes)}"
    )
    holding, mixed = _holding(guideline.holds, checked)
    after = [(when, report) for when, report in checked if when == _AFTER]
    errors, missing = _incomplete(holding, checked, (_AFTER,))
    short = mixed + _short(holding, after, listed) + errors
    if short:
        return Line(title, by, _join(short), NOT_FOLLOWED, basis=basis)
    if missing:
        return Line(title, by, _join(missing), UNCHECKED, basis=basis)
    if holding:
        return Line(title, by, f"Held by {_held_by(holding)}", OK, basis=basis)
    *others, last = [_code(port) for port in ports]
    names = f"{', '.join(others)} or {last}" if others else last
    return Line(
        title,
        by,
        f"Its spec states no limit with {_holds(guideline.holds)} on a drop of "
        f"{names}: it could state one from port to port, at the current that "
        "its use draws, as a power switch's of a supply that it passes on, "
        "but none yet of a drop within a net's wiring, which no bench "
        "measures",
        UNCHECKED,
        basis=basis,
    )


def spec_held_lines(
    guidelines: Iterable[signoff_pb2.SpecHeldGuideline],
    circuit: circuit_pb2.Package,
    descriptor: pdk_pb2.Pdk,
    before: Sequence[spec_report_pb2.SpecReport],
    after: Sequence[spec_report_pb2.SpecReport],
    listed: Listed,
    spec: bool,
) -> list[Line]:
    """A line of the Guidelines part for each of the PDK's `guidelines`
    that only a limit of a spec holds, where the block's circuit, `circuit`,
    has what the guideline is of: a resistor (`RESISTOR_SIZE`), a port of
    supply or ground (`SUPPLY_WIRING`). OK where the spec's reports before
    and after layout, `before` and `after`, state a limit that holds it,
    by what the spec states with it (`expect`'s `holds`) at every
    evaluation, and it is met, evaluated at every stage that it holds at
    without an error of its test; Not followed where it falls short, its test
    errs or the spec states it at only some of its evaluations; Unchecked
    where they state none, or don't evaluate it at a stage, or where the
    block has no spec or leaves out its tests that would, as the block
    could state one, its result saying what it could state, not Not OK, as
    the user decided ("unchecked should not result in a 'Not OK' rating";
    proposals/done/pdk_rules.md, G28). It rates what the spec states, and
    checks nothing of the layout."""
    checked = []
    for when, reports in ((_BEFORE, before), (_AFTER, after)):
        for report in spec_reading.merge(reports):
            summarize(report)
            checked.append((when, report))
    found = []
    for guideline in guidelines:
        if guideline.holds == holds_pb2.RESISTOR_SIZE:
            classes = _resistors(circuit)
            if not classes:
                continue
            line = _resistor_size_line(guideline, classes, descriptor, checked, listed)
        elif guideline.holds == holds_pb2.SUPPLY_WIRING:
            ports = _supplies(circuit)
            if not ports:
                continue
            line = _supply_wiring_line(guideline, ports, checked, listed)
        else:
            raise ValueError(f"{guideline.title}: a guideline that nothing holds")
        if not spec:
            line = replace(
                line,
                result="None: it has no spec, which would state the limit that holds it",
                status=UNCHECKED,
                resting="",
            )
        found.append(line)
    return found


def lines(
    block: str,
    pdk: str,
    answers: signoff_pb2.Signoff,
    reports: Reports,
    listed: Listed,
    layout: bool,
    spec: bool,
    listed_guidelines: Sequence[str] = (),
) -> list[Line]:
    """The table's lines on `pdk`, whose whole catalogue is `answers`
    (`signoff.load`), from its `reports`, by what `block` lists there: DRC,
    LVS, the matching and symmetry tests and the drops, each hazard of the
    catalogue in its order, and the spec, then, of a block with a layout,
    the guideline deck's outputs, G13's and the guidelines that only a
    spec's limit holds (`spec_held_lines`), each rated, but those rated
    Unlisted, which the table doesn't list (`OK`). Of a block without a
    layout, a line says that its layout's checks don't apply. Raises
    ValueError where a check that the block has has no report."""

    def need(found: Any, check: str) -> Any:
        if found is None:
            raise ValueError(f"no report of {check}")
        return found

    found: list[Line] = []
    verdict: dict[str, list[str]] = {}
    if layout:
        drc = need(reports.drc, "drc")
        verdict = drc_verdict(drc, answers, listed, reports.drc_rules)
        found += [
            drc_line(drc, answers, listed, verdict),
            lvs_line(need(reports.lvs, "lvs")),
            *_matching_basis_lines(
                need(reports.matching, "matching"),
                answers,
                listed,
            ),
            *symmetry_lines(need(reports.symmetry, "symmetry"), listed),
            *([gaps_alike_line(reports.signoff)] if reports.signoff else []),
        ]
    else:
        found.append(
            Line(
                "Layout",
                "",
                "None, so DRC, LVS and every check of a layout don't apply",
                UNCHECKED,
            )
        )
    own: dict[str, Callable[[], Line]] = {
        "electromigration": lambda: electromigration_line(
            need(reports.electromigration, "electromigration"),
            answers.electromigration,
            block,
            listed,
        ),
        "resistor_currents": lambda: resistor_currents_line(
            need(reports.resistor_currents, "resistor_currents"), block, listed
        ),
        "preferred_resistor_currents": lambda: resistor_currents_line(
            need(reports.preferred_resistor_currents, "preferred_resistor_currents"),
            block,
            listed,
            resistor_currents_reading.PREFERRED,
        ),
        "high_voltage_wells": lambda: high_voltage_wells_line(
            need(reports.high_voltage_wells, "high_voltage_wells"), block, listed
        ),
        "poly_currents": lambda: poly_currents_line(
            need(reports.poly_currents, "poly_currents"), block, listed
        ),
        "narrow_poly": lambda: poly_currents_line(
            need(reports.narrow_poly, "narrow_poly"),
            block,
            listed,
            poly_currents_reading.NARROW,
        ),
        "hot_carriers": lambda: hot_carriers_line(
            need(reports.hot_carriers, "hot_carriers"), block, listed
        ),
        "diode_bias": lambda: diode_bias_line(
            need(reports.diode_bias, "diode_bias"), block, listed
        ),
    }
    purposes = {
        "well_bias": "reliability",
        "tap_contacts": "reliability",
        "preferred_resistor_currents": "reliability and electrical performance",
        "narrow_poly": "electrical performance",
        "hot_carriers": "reliability",
        "redundant_cuts": "manufacturing yield and reliability",
        "matched_cuts": "matching variation and electrical performance",
        "mos_capacitor_area": "manufacturing yield",
        "speed_critical_fanout": "reliability",
        "butted_taps": "reliability",
        "source_tap_distance": "reliability",
        "guard_rings": "reliability",
        "u_shaped_diffusion": "manufacturing yield",
        "routing_over_resistors": "electrical performance",
    }
    for hazard, answer in catalogue.hazards(answers):
        how = answer.WhichOneof("answer") if answer is not None else None
        if hazard == "voltages" and layout and how is not None:
            voltage_rows = voltages_lines(
                need(reports.voltages, "voltages"), block, listed, reports.circuit
            )
            found.extend(
                line
                for line in voltage_rows
                if how != "unchecked" or line.result.startswith("Fails: ")
            )
            continue
        if how is None:
            line = Line(
                _title(hazard),
                "",
                "Unanswered by the PDK's descriptor",
                UNSUPPORTED,
            )
        elif how == "unchecked":
            mine = own[hazard]() if layout and hazard in own else None
            line = _unanswered_line(hazard, answer, mine, listed, pdk)
        elif not layout:
            continue
        elif hazard in own:
            line = own[hazard]()
        elif how == "deck":
            line = deck_line(
                hazard, answer, need(reports.drc, "drc"), answers, listed, verdict
            )
        else:
            line = signoff_line(
                hazard, answer, need(reports.signoff, "signoff"), listed
            )
        if answer is not None and answer.guideline:
            purpose = purposes.get(hazard)
            if hazard == "contact_coverage" and answer.purposes:
                purpose = _purposes(answer.purposes)
            if purpose:
                suffix = (
                    purpose
                    if purpose.startswith("purpose not stated")
                    else f"for {purpose}"
                )
                by = f"{line.by}; {suffix}" if line.by else suffix.capitalize()
                line = replace(line, by=by)
            line = replace(
                line,
                status=NOT_FOLLOWED if line.status == NOT_OK else line.status,
                basis="guideline",
            )
        found.append(line)
    if spec:
        found.append(spec_line(reports.spec, reports.postlayout, listed, layout))
    else:
        found.append(
            Line(
                "Spec",
                "",
                "None: nothing judges the block, so no other block can use it",
                UNCHECKED,
            )
        )
    if layout:
        drc = need(reports.drc, "drc")
        accepted = guidelines.listed_declines(listed_guidelines, locate=_located)
        # The package's guideline IDs that Ledare's checks judge, the PDK's.
        matched = {item.guideline for item in answers.package_guidelines.matched_cuts}
        judged = matched | set(answers.package_guidelines.redundant_cuts)
        outside, _ = guidelines.scope(drc, need(reports.signoff, "signoff"), matched)
        scoped = sorted(
            {
                output.guideline
                for output in drc.guidelines
                if output.guideline in matched
            }
        )
        found = [
            replace(
                line,
                result=_join(
                    [
                        line.result,
                        "Intent scope: matched devices' contacts and first vias, "
                        "where resistance variation matters to matching; "
                        "guideline-deck findings outside it: "
                        + ", ".join(
                            f"{name} {outside.get(name, 0)}" for name in scoped
                        ),
                    ]
                ),
            )
            if line.check == "Matched cuts" and scoped
            else line
            for line in found
        ]
        found.extend(
            _package_guidelines(
                drc,
                accepted,
                judged,
                need(reports.signoff, "signoff"),
                answers.package_guidelines.relaxed_widths,
                answers.package_guidelines.end_pads,
            )
        )
        descriptor = pdk_lib.load(pdk).descriptor
        rules = descriptor.layout
        for kind, percent, source in (
            ("", "relaxed_line_width_percent", rules.relaxed_line_width_source),
            ("end_cap", "relaxed_end_cap_percent", rules.relaxed_end_cap_source),
            ("enclosure", "relaxed_enclosure_percent", rules.relaxed_enclosure_source),
            ("space", "relaxed_space_percent", rules.relaxed_space_source),
        ):
            if rules.HasField(percent):
                found.append(
                    _g13_line(
                        need(reports.signoff, "signoff"),
                        accepted,
                        getattr(rules, percent),
                        source,
                        kind,
                    )
                )
        for layer, percent, source in (
            (
                "poly",
                "relaxed_poly_to_diffusion_percent",
                rules.relaxed_poly_to_diffusion_source,
            ),
            ("diff", "relaxed_step_percent", rules.relaxed_step_source),
        ):
            if rules.HasField(percent):
                found.append(
                    _rows_line(
                        need(reports.signoff, "signoff"),
                        getattr(rules, percent),
                        source,
                        layer,
                    )
                )
        if answers.spec_held_guidelines:
            found += spec_held_lines(
                answers.spec_held_guidelines,
                need(reports.circuit, "circuit"),
                descriptor,
                reports.spec,
                reports.postlayout,
                listed,
                spec,
            )
    # What the PDK can't support in the block isn't listed (`OK`).
    return [
        replace(line, status=NOT_FOLLOWED)
        if line.basis == "guideline" and line.status == NOT_OK
        else line
        for line in found
        if line.status != UNLISTED
    ]


# G13's findings by kind (`G13Line.kind`): the line's title, what its
# figure relaxes, the statement that keeps the minimum, and what a finding
# is, one and many.
_G13 = {
    "": (
        "Relaxed metal line width",
        "the least width",
        "least_widths",
        ("line", "lines"),
        "with room left at the least width",
    ),
    "end_cap": (
        "Relaxed gate end cap",
        "the least end cap past the diffusion",
        "least_end_caps",
        ("end cap", "end caps"),
        "with room left at the least",
    ),
    "enclosure": (
        "Relaxed cut enclosure",
        "the least metal enclosure of a cut, at its sides and its ends,",
        "least_enclosures",
        ("cut", "cuts"),
        "with room left at the least enclosure",
    ),
    "space": (
        "Relaxed metal space",
        "the least space between two nets' metal",
        "least_spaces",
        ("pair", "pairs"),
        "nearer than the relaxed space",
    ),
}


def _g13_line(
    report: report_pb2.SignoffReport,
    accepted: Mapping[str, tuple[dict[str, int], str]],
    percent: int,
    source: str,
    kind: str = "",
) -> Line:
    """G13's check of the block's cells for one kind of its findings
    (`kind`, `G13Line.kind`): each a least-width metal line, a gate's
    least end cap or a cut's least enclosure that had room for the PDK's
    relaxed figure, `percent` above the least, Ledare's reading of
    `source` (the descriptor's), counted by what explains them, the
    block's statement, the pass's outcome, or the block's pinned decline
    of G13, and those that nothing explains, which fail the block's DRC
    test (`guidelines.problems`)."""
    title, least, statement, (one, many), left = _G13[kind]
    by = (
        f"Ledare's G13 check: {percent} % above {least} "
        f"(Ledare's reading of {source}), rounded up to the grid"
    )
    findings = [f for f in report.g13_lines if f.kind == kind]
    if not findings:
        return Line(title, by, "No findings", OK, basis="guideline")
    stated: dict[str, int] = {}
    explained: dict[str, int] = {}
    unexplained = 0
    for finding in findings:
        if finding.why and finding.statement == statement:
            stated[finding.why] = stated.get(finding.why, 0) + 1
        elif finding.why and finding.statement == "outcome":
            explained[finding.why] = explained.get(finding.why, 0) + 1
        else:
            unexplained += 1
    parts = [
        f"Accepts {statement} ({count}): {why}" for why, count in sorted(stated.items())
    ]
    parts += [
        f"{count} {one if count == 1 else many} {left}: {why}"
        for why, count in sorted(explained.items())
    ]
    if unexplained and "G13" in accepted:
        parts.append(f"Accepts guideline_decline ({unexplained}): {accepted['G13'][1]}")
    elif unexplained:
        parts.append(
            f"{unexplained} {one if unexplained == 1 else many} "
            + ("nearer than the relaxed space" if kind == "space" else "with room")
            + " and no recorded outcome"
        )
    return Line(title, by, _join(parts), NOT_FOLLOWED, basis="guideline")


# The rows' figures that Ledare draws beyond the PDK's least, by the layer
# of the `least_spaces` statement that keeps them at it: the line's title
# and what its figure relaxes.
_ROWS = {
    "poly": (
        "Relaxed poly-to-diffusion space",
        "the least space from poly to diffusion and to taps",
    ),
    "diff": (
        "Relaxed step gate end",
        "the least end of the wider gate where a row steps between widths",
    ),
}


def _rows_line(
    report: report_pb2.SignoffReport, percent: int, source: str, layer: str
) -> Line:
    """The rows' figure that `layer`'s `least_spaces` statements keep at
    the PDK's least ("poly" or "diff", `_ROWS`), which Ledare draws
    `percent` above it, its reading of `source` (the descriptor's): OK
    where no cell of the block states it, and otherwise each statement's
    scope, the cells whose rows it keeps at the least, and its reason."""
    title, least = _ROWS[layer]
    by = (
        f"Ledare's rows: {percent} % above {least} "
        f"(Ledare's reading of {source}), rounded up to the grid"
    )
    paths: dict[str, set[str]] = {}
    for stated in report.stated_least_rows:
        if layer in stated.layers:
            paths.setdefault(stated.why, set()).add(stated.path)
    if not paths:
        return Line(
            title,
            by,
            "No least_spaces statement: the rows draw the relaxed figure",
            OK,
            basis="guideline",
        )
    parts = [
        f"Accepts least_spaces (layers={layer}, "
        + ", ".join(
            "the block's rows" if not path else f"{path}'s rows"
            for path in sorted(paths[why])
        )
        + f"): {why}"
        for why in sorted(paths)
    ]
    return Line(title, by, _join(parts), NOT_FOLLOWED, basis="guideline")


def _package_guidelines(
    report: verification_pb2.DrcReport,
    accepted: Mapping[str, tuple[dict[str, int], str]],
    judged: Collection[str],
    signoff: report_pb2.SignoffReport | None = None,
    relaxed_widths: Collection[str] = (),
    end_pads: Collection[str] = (),
) -> list[Line]:
    """The guideline deck's outputs, one line per published ID, but those
    that Ledare's checks judge, `judged`; the findings of the guidelines
    that G13 answers, `relaxed_widths` and `end_pads`, the PDK's
    (`Signoff.package_guidelines`), read with `signoff`, the block's
    sign-off report: its `least_widths` and `no_end_pads` statements and
    the blockers that the end-pad pass recorded, of which a `no_notch_fill`
    statement's show with its reason."""
    groups = guidelines.grouped(report)
    result: list[Line] = []
    for name, findings in sorted(groups.items()):
        if name in judged:
            # Matched cuts and redundant cuts have Ledare judges whose
            # intent and block statements the raw deck cannot see.
            continue
        outputs = [output for output in report.guidelines if output.guideline == name]
        # The package's title of the outputs, which its ledger gives and its
        # report carries, or else their descriptions; the published ID stays
        # with its source in "What checked it".
        check = (
            _join(sorted({output.title for output in outputs if output.title}))
            or _join(
                sorted({output.description for output in outputs if output.description})
            )
            or name
        )
        purposes = sorted(
            {
                rules_pb2.GuidelinePurpose.Name(purpose).replace("_", " ")
                for output in outputs
                for purpose in output.purposes
            }
        )
        by = f"The DRC package's guideline deck ({name})"
        if purposes:
            by += f"; for {_and(purposes)}"
        if not findings:
            result.append(Line(check, by, "No findings", OK, basis="guideline"))
            continue
        if name in relaxed_widths and signoff is not None:
            stated: dict[str, int] = {}
            remaining = []
            for finding in findings:
                if why := guidelines.stated_width_why(finding, signoff):
                    stated[why] = stated.get(why, 0) + 1
                else:
                    remaining.append(finding)
            parts = [
                f"Accepts least_widths ({count}): {why}"
                for why, count in sorted(stated.items())
            ]
            if remaining:
                parts.append(
                    f"{len(remaining)} finding(s) without a statement"
                    + (
                        f"; declined by the block: {accepted[name][1]}"
                        if name in accepted
                        else "; no block decline"
                    )
                    + f"; at {guidelines.places(remaining)}"
                )
            result.append(
                Line(check, by, _join(parts), NOT_FOLLOWED, basis="guideline")
            )
            continue
        if name in end_pads:
            stated: dict[str, int] = {}
            remaining = []
            for finding in findings:
                if why := guidelines.stated_pad_why(finding, signoff):
                    stated[why] = stated.get(why, 0) + 1
                else:
                    remaining.append(finding)
            parts = [
                f"Accepts no_end_pads ({count}): {why}"
                for why, count in sorted(stated.items())
            ]
            generated = [
                finding
                for finding in remaining
                if finding.source == cell_pb2.Shape.GENERATED
            ]
            unknown = sum(
                finding.source == cell_pb2.Shape.UNKNOWN for finding in remaining
            )
            block = len(remaining) - len(generated) - unknown
            if generated:
                unfilled: dict[str, int] = {}
                measured: dict[str, int] = {}
                for finding in generated:
                    if why := guidelines.stated_fill_why(finding, signoff):
                        unfilled[why] = unfilled.get(why, 0) + 1
                        continue
                    reason = guidelines.measured_pad_blocker(finding, signoff)
                    measured[reason] = measured.get(reason, 0) + 1
                parts.extend(
                    f"Accepts no_notch_fill ({count}): {why}"
                    for why, count in sorted(unfilled.items())
                )
                parts.extend(
                    f"{count} on generated landings left without a pad: {reason}"
                    for reason, count in sorted(measured.items())
                    if reason
                )
                if "" in measured:
                    parts.append(
                        f"{measured['']} on generated landings with no recorded "
                        "blocker, where Ledare's reading and the deck's differ: "
                        + guidelines.places(
                            [
                                f
                                for f in generated
                                if not guidelines.measured_pad_blocker(f, signoff)
                            ]
                        )
                    )
            if unknown:
                parts.append(
                    f"{unknown} finding{'s' if unknown != 1 else ''} have "
                    "untraceable landing provenance: "
                    + guidelines.places(
                        [f for f in remaining if f.source == cell_pb2.Shape.UNKNOWN]
                    )
                )
            if block:
                parts.append(
                    f"{block} finding{'s' if block != 1 else ''} on "
                    "block-drawn landings: "
                    + guidelines.places(
                        [f for f in remaining if f.source == cell_pb2.Shape.BLOCK]
                    )
                )
            if name in accepted:
                parts.append(f"Declined by the block: {accepted[name][1]}")
            result.append(
                Line(check, by, _join(parts), NOT_FOLLOWED, basis="guideline")
            )
            continue
        entry = accepted.get(name)
        description = f"{len(findings)} finding{'s' if len(findings) != 1 else ''}"
        if entry:
            description += f"; declined by the block: {entry[1]}"
            description += f"; at {guidelines.places(findings)}"
        else:
            description += f"; no block decline; at {guidelines.places(findings)}"
        result.append(Line(check, by, description, NOT_FOLLOWED, basis="guideline"))
    return result


# What a line's rating rests on where it is against one of Ledare's
# estimates of a check's figure (`_against`).
_AGAINST = "against Ledare's"

# What the table's introduction adds where a line is against one of
# Ledare's estimates, or against the block's own figure in its place
# (proposals/done/estimates.md, "The sign-off table").
_ESTIMATES_INTRO = (
    "A line against Ledare's estimate, or Ledare's rough estimate, is held to "
    "a figure that the PDK doesn't publish, which Ledare chose "
    "(ledare/pdk/<pdk>_estimates.txtpb), and is not the foundry's sign-off; "
    "one against the block's own figure is held to the figure that its "
    "BUILD.bazel gives in the estimate's place; and a process's heading "
    "counts the lines against Ledare's estimates within OK, Not OK and Not "
    "followed."
)


# What a Voltages line's rating rests on where the block's own figure for a
# class's transients holds an item of it (`voltages_lines`), which a
# process's heading counts.
_OWN_TRANSIENTS = "transients against the block's own figure"

# What the table's introduction adds where a line rests on it.
_OWN_TRANSIENTS_INTRO = (
    "A line with transients against the block's own figure holds the items "
    "of a class of its devices that its activities put past the voltage "
    "figures that hold them at DC to a peak and a time past those figures in "
    "each period that its BUILD.bazel gives, with why, in their place: the "
    "block's judgment, not the foundry's or the PDK's figure; and a process's "
    "heading counts those lines within OK and Not OK."
)


def _rests(line: Line) -> bool:
    """Whether `line`'s rating is against one of Ledare's estimates of a
    check's figure, or the block's own figure in its place."""
    return _AGAINST in line.resting or "against the block's own figure" in line.resting


def heading(pdk: str, found: Sequence[Line], part: str = "") -> str:
    """A process's section's heading, with how many of its lines, `found` as
    `lines` gives them, are of each of the block's ratings, in the user's
    order, then, after a semicolon, how many are Unsupported, each only
    where it has a line: "gf180mcuD rules: 13 OK, 1 Not OK", "gf180mcuD
    guidelines: 12 OK, 3 Not followed", "sky130A: 12 OK; 3 Unsupported".
    Without a count of 0, as the user asked (2026-10-30), and of Unlisted,
    which the table doesn't list (`OK`). Within OK, Not OK and Not followed,
    how many are against Ledare's estimates of a check's figures, and how
    many hold their transients against the block's own figure in place of
    the PDK's: "sky130A: 13 OK (2 against Ledare's estimates, 1 with
    transients against the block's own figure), 1 Not OK"; a line against
    the block's own figure in place of one of Ledare's estimates is counted
    as neither, as before, which "with transients" tells apart."""

    def counted(statuses: Sequence[str]) -> str:
        parts = []
        for status in statuses:
            count = sum(line.status == status for line in found)
            if not count:
                continue
            against = sum(
                line.status == status and _AGAINST in line.resting for line in found
            )
            own = sum(
                line.status == status and _OWN_TRANSIENTS in line.resting
                for line in found
            )
            resting = [
                text
                for n, text in (
                    (
                        against,
                        f"{against} against Ledare's estimate{'s' if against > 1 else ''}",
                    ),
                    (own, f"{own} with transients against the block's own figure"),
                )
                if n
            ]
            parts.append(
                f"{count} {status}"
                + (
                    f" ({', '.join(resting)})"
                    if resting and status in (OK, NOT_OK, NOT_FOLLOWED)
                    else ""
                )
            )
        return ", ".join(parts)

    summary = "; ".join(
        part
        for part in (
            counted((OK, UNCHECKED, NOT_OK, NOT_FOLLOWED)),
            counted((UNSUPPORTED,)),
        )
        if part
    )
    return f"## {pdk}{' ' + part if part else ''}" + (f": {summary}" if summary else "")


def _rated(line: Line) -> str:
    """A line's first column: its check and its rating, and what its result
    rests on that the PDK doesn't publish, "Spec: OK, with Ledare's
    estimated resistor mismatch"."""
    rated = f"{line.check}: {line.status}"
    return f"{rated}, {line.resting}" if line.resting else rated


def _cell(text: str) -> str:
    """`text` as a cell of a Markdown table: on one line, its pipes
    escaped."""
    return " ".join(text.split()).replace("|", "\\|")


def _located(rlocation: str) -> Path:
    """The file at `rlocation`, a path in the runfiles, or a path."""
    if Path(rlocation).is_absolute():
        return Path(rlocation)
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    return Path(located or rlocation)


_Report = TypeVar("_Report", bound=Message)


def _binary(message: type[_Report], rlocations: Sequence[str] | None) -> _Report | None:
    """The report of `message` at `rlocations`, one, as its action wrote it,
    binary; None for none. Refuses one that names no cell, as the tests do
    (`report_files.read_report`)."""
    if not rlocations:
        return None
    if len(rlocations) != 1:
        raise ValueError(f"{len(rlocations)} reports where a check writes one")
    report = message.FromString(_located(rlocations[0]).read_bytes())
    if not getattr(report, "cell"):
        raise ValueError(f"{rlocations[0]} is no {message.__name__}: it names no cell")
    return report


def read(process: Process) -> Reports:
    """The reports that `process` names."""
    paths = process.reports

    def spec(check: str) -> list[spec_report_pb2.SpecReport]:
        return spec_reading.read([str(_located(path)) for path in paths.get(check, [])])

    lyrdbs = [_located(path) / "drc.lyrdb" for path in paths.get("drc_files", [])]
    return Reports(
        drc=_binary(verification_pb2.DrcReport, paths.get("drc")),
        drc_rules=[
            rule
            for lyrdb in lyrdbs
            if lyrdb.exists()
            for rule in klayout_report.read_klayout_categories(lyrdb)
        ],
        lvs=_binary(verification_pb2.LvsReport, paths.get("lvs")),
        signoff=_binary(report_pb2.SignoffReport, paths.get("signoff")),
        matching=_binary(verification_pb2.MatchingReport, paths.get("matching")),
        symmetry=_binary(verification_pb2.SymmetryReport, paths.get("symmetry")),
        electromigration=_binary(
            verification_pb2.ElectromigrationReport, paths.get("electromigration")
        ),
        voltages=_binary(voltages_report_pb2.VoltagesReport, paths.get("voltages")),
        resistor_currents=_binary(
            resistor_currents_report_pb2.ResistorCurrentsReport,
            paths.get("resistor_currents"),
        ),
        preferred_resistor_currents=_binary(
            resistor_currents_report_pb2.ResistorCurrentsReport,
            paths.get("preferred_resistor_currents"),
        ),
        poly_currents=_binary(
            poly_currents_report_pb2.PolyCurrentsReport, paths.get("poly_currents")
        ),
        narrow_poly=_binary(
            poly_currents_report_pb2.PolyCurrentsReport, paths.get("narrow_poly")
        ),
        hot_carriers=_binary(
            hot_carriers_report_pb2.HotCarriersReport, paths.get("hot_carriers")
        ),
        diode_bias=_binary(
            diode_bias_report_pb2.DiodeBiasReport, paths.get("diode_bias")
        ),
        high_voltage_wells=_binary(
            high_voltage_wells_report_pb2.HighVoltageWellsReport,
            paths.get("high_voltage_wells"),
        ),
        spec=spec("spec"),
        postlayout=spec("postlayout"),
        circuit=_package(paths.get("circuit")),
    )


def _package(rlocations: Sequence[str] | None) -> circuit_pb2.Package | None:
    """The circuit at `rlocations`, one, as the layout's action wrote it,
    binary; None for none. Refuses one that names no top module."""
    if not rlocations:
        return None
    if len(rlocations) != 1:
        raise ValueError(f"{len(rlocations)} circuits where a layout writes one")
    package = circuit_pb2.Package.FromString(_located(rlocations[0]).read_bytes())
    if not package.top:
        raise ValueError(f"{rlocations[0]} is no Package: it names no top module")
    return package


# Every estimate of a check's figures, which the table's programs carry for
# the block's processes: what the checks' readers read, together.
_ESTIMATED = {
    **electromigration_estimates_listing.ESTIMATES,
    **hot_carriers_estimates_listing.ESTIMATES,
    **matching_estimates_listing.ESTIMATES,
    **narrow_poly_estimates_listing.ESTIMATES,
    **poly_currents_estimates_listing.ESTIMATES,
    **signoff_estimates_listing.ESTIMATES,
    **voltages_estimates_listing.ESTIMATES,
}


def answers_of(pdk: pdk_lib.Pdk) -> signoff_pb2.Signoff:
    """`pdk`'s whole catalogue (`signoff.load`), with each figure that it
    leaves out filled from Ledare's estimates of the checks' figures, as the
    checks' programs fill it (`check_estimates.filled`)."""
    estimated = check_estimates.load(pdk, _ESTIMATED, estimates_pb2.PdkEstimate)
    return check_estimates.filled(signoff_lib.load(pdk), estimated).answers


def render(block: Block, target: str) -> str:
    """The table of `block`, as `target`, its binary, writes it: a section
    of each process, in the block's order, its lines from its reports and
    its PDK's whole catalogue (`signoff.load`), with the figures that it
    leaves out filled from Ledare's estimates (`answers_of`)."""
    sections = []
    for process in block.processes:
        if process.listed:
            if not block.checks:
                raise ValueError(
                    "--listed requires --check=<check> to declare valid check keys"
                )
            listed_entries, listed_unchecked = listing.listed(
                process.listed,
                block.checks,
                locate=_located,
            )
        else:
            listed_entries, listed_unchecked = {}, {}
        found = lines(
            block.label,
            process.pdk,
            answers_of(pdk_lib.load(process.pdk)),
            read(process),
            Listed(
                unfinishing=frozenset(block.unfinishing),
                unsimulated=block.unsimulated,
                estimates={
                    **listing.declined(block.declined),
                    **listing.overridden(block.overridden).get(process.pdk, {}),
                },
                taken=listing.taken(
                    block.declined, block.overridden, block.figures, process.pdk
                ).of(
                    [
                        name
                        for name, entry in _ESTIMATED.items()
                        if process.pdk in estimates.Listed(*entry).pdks
                    ]
                ),
                transient_figures=listing.transient_figures(
                    block.transient_figures
                ).get(process.pdk, {}),
                diagram=block.diagram,
                listed_entries=listed_entries,
                listed_unchecked=listed_unchecked,
            ),
            block.layout,
            block.spec,
            process.listed_guidelines,
        )
        sections.append((process.pdk, found))
    intro = _INTRO
    if any(_rests(line) for _, found in sections for line in found):
        intro += " " + _ESTIMATES_INTRO
    if any(_OWN_TRANSIENTS in line.resting for _, found in sections for line in found):
        intro += " " + _OWN_TRANSIENTS_INTRO
    out = [
        f"<!-- Rendered by `bazel run {target}`. -->",
        "",
        f"# Sign-off of {block.label}",
        "",
        intro,
    ]
    for pdk, found in sections:
        for part, basis in (("rules", "rule"), ("guidelines", "guideline")):
            selected = [line for line in found if line.basis == basis]
            if part == "guidelines" and not selected:
                continue
            out += [
                "",
                heading(pdk, selected, part),
                "",
                "| Check | Result | What checked it |",
                "|---|---|---|",
                *(
                    f"| {_cell(_rated(line))} | {_cell(line.result)} | {_cell(line.by)} |"
                    for line in selected
                ),
            ]
    return "\n".join(out) + "\n"


def main(argv: Sequence[str]) -> int:
    try:
        options, block = parse(arguments.expanded(argv))
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 2
    if not options.target:
        print("give --target", file=sys.stderr)
        return 2
    try:
        table_file.write(render(block, options.target), options.output)
    except (OSError, ValueError, text_format.ParseError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
