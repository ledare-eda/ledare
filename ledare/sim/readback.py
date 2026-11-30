# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What ngspice simulated of Ledare's estimate of each finger's stress, read
back from ngspice's own state, which is the estimate's guarantee: the
netlister writes the scale on each extracted finger and the copies of the
models write the estimate into the PDK's subcircuits (ledare/sim/stress.py),
and their checks of the text give early, clear errors, but what ngspice
simulated is what this module reads, after it has built the circuit.

A deck of a PDK whose MOSFET subcircuits take the scale
(`Simulation.stress_subcircuits`) reads back, after each seed's analyses,
every BSIM4 instance that ngspice built, by its flattened name, with its
model and its w, l, sa, sb, nf, delvto and mulu0 as ngspice has them: a
`Source` says how, and parses what it wrote into `Instance`s. Of a Monte
Carlo sample that deals mismatch, the deck then reads the circuit again with
every dealt value negated (`mismatch.SIGN`) and reads it back once more: the
PDK's subcircuits add each finger's mismatch to the same delvto and mulu0
that carry the stress, so the mean of the two reads is the stress alone, to
rounding, whatever the PDK's coefficients of the mismatch are, and no name
is mapped to a finger.

`check` holds each instance to `stress.shift` for its own w, l, sa and sb at
its session's scale, (0, 1) where sa or sb isn't above 0 or nf isn't 1, as
the subcircuits take it (`ledare_stress_on`), and records the scale that
ngspice's delvto shows. It refuses an instance of a device that isn't
BSIM4, or of a model that is no MOSFET class's cell's, by the model's name
without ngspice's bin suffix (`nfet_03v3.9` is `nfet_03v3`'s), and a
session whose netlist carries several scales, which the check can't tell
apart. ngspice reads the estimate through numparam, which passes each
`.param` on as 16 digits of text, and the card's value through its own
parser, so it agrees with `stress.shift` to rounding, not to the bit: a
value is held within `TOLERANCE` of the size of the terms that give it, so
that a shift near 0 by cancellation is held to its terms' rounding.

sky130A's models take BSIM4's own stress in their cards, and no scale: no
deck of theirs reads anything back.
"""

from __future__ import annotations

import math
import re
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from types import MappingProxyType
from typing import Protocol

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.sim import session_pb2, stress
from ledare.sim.kernel import SimulationError

# What an instance's record holds, as ngspice names its BSIM4 instance
# parameters.
PARAMETERS = ("w", "l", "sa", "sb", "nf", "delvto", "mulu0")

# How far ngspice's delvto and mulu0 may be from `stress.shift`'s, relative
# to the size of the terms that give them: some 45 times a double's
# rounding, where the probes of the buck stage's and the folded cascode's
# extracted fingers found at most 2.2e-16.
TOLERANCE = 1e-14

# The suffix of the tag of a sample's read-back of its circuit with every
# dealt value negated: "3n" of sample 3.
NEGATED = "n"

# The name of an output that a seed's analysis writes, "<seed>_<index>.raw",
# by which a reader finds the seeds of a session's result.
_ANALYSIS = re.compile(r"^(\d+)_\d+\.raw$")


class ReadbackError(SimulationError):
    """A session's read-back shows that ngspice didn't simulate Ledare's
    estimate of each finger's stress as its netlist states it."""


@dataclass(frozen=True)
class Instance:
    """A BSIM4 instance as ngspice has it: its flattened name, as
    "m.xdut.x0.m0", ngspice's device, as "BSIM4v5", its model, as
    "nfet_03v3.9", and its parameters, in metres, volts and fingers."""

    name: str
    device: str
    model: str
    w: float
    l: float  # noqa: E741 - BSIM4's name of the instance's length.
    sa: float
    sb: float
    nf: float
    delvto: float
    mulu0: float


@dataclass(frozen=True)
class Written:
    """A read-back's lines of a deck, and the outputs that they write, each
    named once in them as `<directory>/<name>`, so that merging names each
    member's own (ledare/spec/merge/lib.rs)."""

    commands: tuple[str, ...]
    outputs: tuple[session_pb2.Output, ...]


class Source(Protocol):
    """Where the instances' records come from: the lines that read back
    every BSIM4 instance that ngspice built, after a seed's analyses, into
    outputs named for `tag` in `directory`, and the records, from what
    they wrote. A deck gives it the package that it netlists and the PDK's
    descriptor, which a source may read, as to name the instances that it
    reads. Its `name` is in each session's plan, so that a reader parses
    what a session wrote with the source that wrote it."""

    @property
    def name(self) -> str: ...

    def written(
        self,
        tag: str,
        directory: Path,
        package: circuit_pb2.Package,
        pdk: pdk_pb2.Pdk,
    ) -> Written: ...

    def read(self, outputs: Mapping[str, bytes], tag: str) -> list[Instance]: ...


class ParseError(ReadbackError):
    """What `show` wrote isn't what `Shown` reads: a line that it doesn't
    read, or a block that lacks a row or a value."""


# A number as `show` prints it with `show_exact`, %.17g: no "inf" or "nan",
# which no instance's parameter that the check reads should be.
_NUMBER = re.compile(r"^[-+]?\d+(\.\d+)?(e[-+]\d+)?$")
# A block's header: " BSIM4v5: Berkeley Short Channel IGFET Model-4".
_HEADER = re.compile(r"^ (\S+): \S.*$")
# A row of a block: its name, then a value of each of the block's instances.
_ROW = re.compile(r"^ +(\S+)((?: +\S+)+)$")


def shown(text: str, what: str) -> list[Instance]:
    """The instances that `show m : <PARAMETERS>`, after `set show_exact`,
    wrote in `text`, as ngspice lists them: blocks of instances of one
    device, each its header, a row of the instances' names, one of their
    models and one of each parameter, in `PARAMETERS`' order, and an empty
    line. A ParseError, naming `what` and the line, for any line that it
    doesn't read so; nothing, where ngspice built no instance whose name
    begins with "m", of which `show` writes nothing."""
    found: list[Instance] = []
    lines = text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()

    def refused(at: int, why: str) -> ParseError:
        line = repr(lines[at]) if at < len(lines) else "its end"
        return ParseError(f"{what}: line {at + 1}: {why}: {line}")

    at = 0
    while at < len(lines):
        header = _HEADER.match(lines[at])
        if header is None:
            raise refused(at, "not a block's header")
        device = header[1]
        at += 1
        values: dict[str, list[str]] = {}
        starts: dict[str, int] = {}
        for name in ("device", "model", *PARAMETERS):
            row = _ROW.match(lines[at]) if at < len(lines) else None
            if row is None or row[1] != name:
                raise refused(at, f"not the block's row of {name}")
            values[name], starts[name] = row[2].split(), at
            if len(values[name]) != len(values["device"]):
                raise refused(at, "not a value of each of the block's instances")
            at += 1
        if at >= len(lines) or lines[at] != "":
            raise refused(at, "not the empty line that ends a block")
        at += 1
        for name in PARAMETERS:
            for value in values[name]:
                if not _NUMBER.match(value):
                    raise refused(starts[name], f"{value!r} is no number")
        for column, instance in enumerate(values["device"]):
            numbers = [float(values[name][column]) for name in PARAMETERS]
            found.append(Instance(instance, device, values["model"][column], *numbers))
    return found


class Shown:
    """ngspice's own listing of every MOSFET instance that it built: `show
    m`, after `set show_exact`, which prints each name whole and each value
    exactly (third_party/ngspice/show_exact.patch), into a text output of the
    session's, which `shown` reads."""

    name = "show"

    def written(
        self,
        tag: str,
        directory: Path,
        package: circuit_pb2.Package,
        pdk: pdk_pb2.Pdk,
    ) -> Written:
        output = f"stress_{tag}.show"
        return Written(
            (
                "set show_exact",
                f"show m : {' '.join(PARAMETERS)} > {directory / output}",
            ),
            (session_pb2.Output(name=output, text=True),),
        )

    def read(self, outputs: Mapping[str, bytes], tag: str) -> list[Instance]:
        output = f"stress_{tag}.show"
        if output not in outputs:
            # As the runner's readback.rs says it.
            raise ReadbackError(f"the result has no {output}")
        return shown(outputs[output].decode(), output)


# The known sources by name, which the deck compiler selects explicitly
# (`named`) rather than reading the process global `SOURCE`.
SOURCES: Mapping[str, Source] = MappingProxyType({Shown.name: Shown()})

# The source that decks read back by, which readers parse with: ngspice's
# `show`, which lists every instance from its state.
SOURCE: Source | None = Shown()


def named(name: str) -> Source:
    """The read-back source called `name`, independent of the process global
    `SOURCE`; raises ReadbackError where `name` names no known source."""
    found = SOURCES.get(name)
    if found is None:
        known = ", ".join(repr(key) for key in sorted(SOURCES))
        raise ReadbackError(f"unknown read-back source {name!r} (known: {known})")
    return found


def source(name: str) -> Source:
    """The source called `name`, which wrote a session's read-back, or a
    ReadbackError where it is not this run's."""
    if SOURCE is None or SOURCE.name != name:
        raise ReadbackError(
            f"the session was read back by {name!r}, which isn't this run's "
            f"source of ngspice's instances ({SOURCE.name if SOURCE else 'none'!r})"
        )
    return SOURCE


def tags(seed: int, negated: bool) -> tuple[str, ...]:
    """The tags of a seed's read-backs: its own, and with `negated`, of a
    Monte Carlo sample, seed above 0, its circuit's with every dealt value
    negated."""
    if negated and seed > 0:
        return (str(seed), f"{seed}{NEGATED}")
    return (str(seed),)


def seeds(outputs: Collection[str]) -> list[int]:
    """The seeds whose analyses a result's `outputs`, by their names, hold."""
    return sorted({int(m[1]) for name in outputs if (m := _ANALYSIS.match(name))})


def cell(model: str) -> str:
    """The cell of a model as ngspice names it: without its bin's suffix."""
    return re.sub(r"\.\d+$", "", model)


@dataclass(frozen=True)
class Checked:
    """What read-backs showed: how many BSIM4 instances they read, a
    sample's once, how many of them took a stress (sa and sb above 0, nf
    1), the scales that their delvto shows (`_instance`), and each problem,
    naming the instance and what ngspice had."""

    instances: int = 0
    fingers: int = 0
    scales: frozenset[float] = frozenset()
    problems: tuple[str, ...] = ()

    def __add__(self, other: Checked) -> Checked:
        return Checked(
            self.instances + other.instances,
            self.fingers + other.fingers,
            self.scales | other.scales,
            self.problems + other.problems,
        )


def check(
    read: Mapping[str, Sequence[Instance]],
    seeds: Sequence[int],
    negated: bool,
    scales: Collection[float],
    cells: Mapping[str, stress.Coefficients],
    *,
    mosfets: int | None = None,
    fingers: int | None = None,
) -> Checked:
    """Holds a session's read-backs, `read` by their tags, of each of
    `seeds`, and with `negated`, of each one's circuit with every dealt
    value negated, of a seed above 0, as a sample deals mismatch, to
    `stress.shift` at the session's scale, the one of
    `scales`, those that its netlist carries, or none, where it carries
    none, with `cells`' coefficients, each of a MOSFET class's cell; and,
    of each seed, ngspice's count of BSIM4 instances to `mosfets`, and of
    those that the stress applies to, as ngspice has their sa, sb and nf, to
    `fingers`, those that the netlist wrote (`spice_writer.Mosfets`): the list
    is ngspice's, and the counts check that every finger that Ledare wrote
    reached ngspice with its geometry."""
    distinct = sorted(set(scales))
    if len(distinct) > 1:
        shown = " and ".join(f"{s:g}" for s in distinct)
        return Checked(
            problems=(
                f"its netlist carries the estimate's scales {shown}, which the "
                "read-back can't tell apart: one a session",
            )
        )
    scale = distinct[0] if distinct else None
    found = Checked()
    for seed in seeds:
        wanted = tags(seed, negated)
        dealt = len(wanted) > 1
        missing = [tag for tag in wanted if tag not in read]
        if missing:
            found += Checked(problems=(f"seed {seed}: no read-back {missing[0]!r}",))
            continue
        own = read[wanted[0]]
        other = read[wanted[1]] if dealt else own
        if [i.name for i in own] != [i.name for i in other]:
            found += Checked(
                problems=(
                    f"seed {seed}: its circuit with the dealt values negated has "
                    "other instances",
                )
            )
            continue
        bsim4 = [i for i in own if i.device.startswith("BSIM4")]
        applies = [i for i in bsim4 if i.sa > 0 and i.sb > 0 and i.nf == 1]
        if mosfets is not None and len(bsim4) != mosfets:
            found += Checked(
                problems=(
                    f"seed {seed}: ngspice built {len(bsim4)} BSIM4 instances, where "
                    f"the netlist writes {mosfets} MOSFETs",
                )
            )
        if fingers is not None and len(applies) != fingers:
            found += Checked(
                problems=(
                    f"seed {seed}: the stress applies to {len(applies)} of ngspice's "
                    "instances, by their sa, sb and nf, where the netlist writes "
                    f"{fingers} such fingers",
                )
            )
        for a, b in zip(own, other, strict=True):
            found += _instance(seed, a, b if dealt else None, scale, cells)
    return found


def _instance(
    seed: int,
    own: Instance,
    negated: Instance | None,
    scale: float | None,
    cells: Mapping[str, stress.Coefficients],
) -> Checked:
    where = f"seed {seed}: {own.name} ({own.model})"
    if not own.device.startswith("BSIM4"):
        return Checked(
            1, 0, frozenset(), (f"{where} is a {own.device} instance, not BSIM4's",)
        )
    coefficients = cells.get(cell(own.model))
    if coefficients is None:
        return Checked(
            1, 0, frozenset(), (f"{where}: its model is no MOSFET class's cell's",)
        )
    other = negated or own
    for instance, negation in ((own, ""), (other, " with the dealt values negated")):
        for p in PARAMETERS:
            value = getattr(instance, p)
            if not math.isfinite(value):
                return Checked(
                    1,
                    0,
                    frozenset(),
                    (f"{where}: {p} {value!r}{negation}, not finite",),
                )
    problems = [
        f"{where}: {p} {getattr(own, p)!r}, and {getattr(other, p)!r} with the "
        "dealt values negated"
        for p in ("w", "l", "sa", "sb", "nf")
        if getattr(own, p) != getattr(other, p)
    ]
    finger = own.sa > 0 and own.sb > 0 and own.nf == 1
    if finger and scale is None:
        problems.append(
            f"{where} has sa and sb, but its session's netlist carries no scale of "
            "the estimate"
        )
        return Checked(1, 1, frozenset(), tuple(problems))
    given = scale or 0.0
    if finger:
        vth, mobility = stress.shift(coefficients, own.w, own.l, own.sa, own.sb, given)
        unit, _ = stress.shift(coefficients, own.w, own.l, own.sa, own.sb)
        terms = _terms(coefficients, own)
    else:
        vth, mobility, unit, terms = 0.0, 1.0, 0.0, 0.0
    # Of a sample, the mean of its circuit's and its circuit's with the dealt
    # values negated, which is the stress alone.
    delvto = (own.delvto + other.delvto) / 2
    mulu0 = (own.mulu0 + other.mulu0) / 2
    at = f"at scale {given:g}" if finger else "where it takes none"
    failed = []
    for what, got, want, size in (
        (
            "delvto",
            delvto,
            vth,
            terms * abs(given) + abs(own.delvto) + abs(other.delvto),
        ),
        ("mulu0", mulu0, mobility, abs(mobility) + abs(own.mulu0) + abs(other.mulu0)),
    ):
        had = (
            f"{getattr(own, what)!r}"
            if negated is None
            else f"{getattr(own, what)!r} and {getattr(other, what)!r} with the "
            "dealt values negated"
        )
        bound = TOLERANCE * size
        # A value near the largest double's overflows the mean or the bound's
        # size, and inf > inf, false, would pass any value.
        if not all(math.isfinite(x) for x in (got, want, bound)):
            problems.append(
                f"{where}: {what} {had}, which holds no finite comparison with the "
                f"estimate {at}, {want!r}"
            )
            failed.append(what)
        elif abs(got - want) > bound:
            problems.append(
                f"{where}: {what} {had}, where the estimate {at} gives {want!r}"
            )
            failed.append(what)
    # The scale that its delvto shows, in full: the session's, where its
    # delvto is the estimate's at it, else its ratio to the shift at scale 1,
    # to 12 digits, and 0 for -0. None of a finger whose shift at scale 1 is
    # within the comparison's bound of 0, whose delvto every scale gives: of
    # SA and SB at the reference's distance, or of other SA and SB whose OD
    # is the reference's.
    rounding = TOLERANCE * (terms + abs(own.delvto) + abs(other.delvto))
    if not finger or not abs(unit) > rounding:
        shown: frozenset[float] = frozenset()
    elif "delvto" not in failed:
        shown = frozenset({given + 0.0})
    elif math.isfinite(ratio := delvto / unit):
        shown = frozenset({float(f"{ratio:.12g}") + 0.0})
    else:
        shown = frozenset()
    return Checked(1, int(finger), shown, tuple(problems))


def _terms(coefficients: stress.Coefficients, instance: Instance) -> float:
    """The size of the terms of the rise of a finger's Vth0 at scale 1,
    |KVTH0 / (1 + WKVTH0 / W)| (OD + OD_ref), against which its rounding is
    held."""
    c, i = coefficients, instance
    od = 1 / (i.sa + i.l / 2) + 1 / (i.sb + i.l / 2)
    reference = 2 / (c.reference + i.l / 2)
    return abs(c.kvth0 / (1 + c.wkvth0 / i.w)) * (od + reference)


def checked(
    outputs: Mapping[str, bytes],
    read_back: str,
    seeds: Sequence[int],
    negated: bool,
    scales: Collection[float],
    cells: Mapping[str, stress.Coefficients],
    *,
    mosfets: int | None = None,
    fingers: int | None = None,
) -> Checked:
    """`check` of a session's result, its `outputs` by their names, which
    the source called `read_back` wrote."""
    reader = source(read_back)
    read = {tag: reader.read(outputs, tag) for s in seeds for tag in tags(s, negated)}
    return check(read, seeds, negated, scales, cells, mosfets=mosfets, fingers=fingers)


def raise_problems(found: Checked, session: str) -> None:
    """Raises a ReadbackError of `found`'s problems, of `session`, if it has
    any."""
    if found.problems:
        more = len(found.problems) - 1
        raise ReadbackError(
            f"{session}: ngspice didn't simulate Ledare's estimate of each "
            f"finger's stress as its netlist states it: {found.problems[0]}"
            + (f" (and {more} more)" if more else "")
        )
