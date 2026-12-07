# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A copy of a PDK's models that takes its mismatch from each instance.

A PDK's models draw each device's mismatch with `agauss`, from ngspice's
one sequence of random numbers, in the order in which the netlist's devices
are expanded: a layout that adds, removes or reorders a finger deals the
same numbers to other devices. So Ledare deals them itself (see
ledare/sim/mismatch.py), and simulates its Monte Carlo samples with this
copy, in which each definition of a cell that the descriptor lists
(`Simulation.mismatch_cells`) takes the standard normal value of each of
its random parameters as an instance parameter, `mm_<parameter>`, 0 unless
the instance gives one:

    + vth0 = {0.519+MC_MM_SWITCH*AGAUSS(0,1.0,1)*(slope/sqrt(l*w*mult))}

becomes

    + vth0 = {0.519+MC_MM_SWITCH*((0)+(1.0)/(1)*mm_vth0)*(slope/sqrt(l*w*mult))}

which is the same distribution for a standard normal `mm_vth0`, as
`agauss(mu, alpha, n)` draws from mu + alpha / n N(0, 1). A cell whose
models draw no mismatch may have one added (`MismatchCell.added`), in its
definitions and in those of the cell that Magic extracts it as: GF180MCU's
MIM capacitor's

    .param c_c0='(c_cox*c_area+c_capsw*c_peri)*(1+mc_c_cox_2p0ff)'

becomes

    .param c_c0='((c_cox*c_area+c_capsw*c_peri)*(1+mc_c_cox_2p0ff))*(1+5.27e-08/sqrt(c_area*par)*mm_c_c0)'

which a Monte Carlo sample's netlist gives `par`, its units, besides
`mm_c_c0`. A cell whose mismatch the PDK publishes but its models set to 0
has it put back (`MismatchCell.restored`), as the PDK's other models draw
it: GF180MCU's unsalicided p+ poly resistor's

    .subckt ppolyf_u 1 2 3 ... par=1 ... mis_r=0

becomes, as GF's Xyce models have it,

    .subckt ppolyf_u 1 2 3 ... par=1 ... mis_r='0.7071*0.021*1e-06/sqrt(par*(r_l)*(r_w))*mm_mis_r' mm_mis_r=0

which is how the copy would deal their `agauss(0, var_r, 1)`, and which a
sample's netlist gives `par` too. A cell whose mismatch Ledare estimates,
as the PDK publishes none (`PdkEstimate.mismatch` in estimates.proto),
varies by the estimate's form alone: GF180MCU's 1 kOhm a square poly
resistor's

    .param r_rsh0='rsh_ppolyf_u_1k*(1+...)'

becomes

    .param r_rsh0='(rsh_ppolyf_u_1k*(1+...))*(1+mm_r_rsh0/sqrt(r_l*r_w*par))'

where a sample's netlist writes `mm_r_rsh0` as the estimate's coefficient
times the unit's value (ledare/toolbox/ngspice/compile/netlister.rs), so that an edit of
the coefficient changes no file of the copy. Every other file is copied as
it is. So that a new version of a PDK that draws its mismatch otherwise
fails here rather than in the netlist's order again, these are errors: a
definition of a listed cell whose random parameters aren't the ones
listed, that draws with another function (`gauss`, `aunif`, `unif`,
`limit`), or with two `agauss` in one assignment; a listed cell that no
file defines, or a parameter that none draws; a definition of a cell with
an added or estimated mismatch that doesn't assign its parameter once,
each parameter of its area or its count of units, and one of an
estimated mismatch that draws a random number; a definition of a cell with
a restored mismatch that doesn't set its parameter to 0 once, or uses it
nowhere, or doesn't assign its area or declare its count of units, or uses
that count, or draws a random number; an estimate of a cell that the
descriptor lists as varying; a definition of any other cell that the
descriptor's classes name (`extracted_cell` too) that draws a random
number; and a definition of any of these cells that includes a file or
loads a library's section, whose cards ngspice inserts into it before it
joins continuations, so that they could draw what the copy doesn't see. It
reads each file's cards as ngspice's own reader reads them
(model_cards.py), a definition from its `.subckt` card to its `.ends` card,
and searches and rewrites what ngspice reads of each line of a card.
models.py makes the copy, `--mismatch`, with `Dealing`.
"""

from __future__ import annotations

import re
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field
from typing import assert_never

from ledare.circuit import devices
from ledare.pdk import estimate_part_pb2, pdk_pb2
from ledare.quantity import quantity
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models import model_cards

_AGAUSS = re.compile(r"agauss\s*\(", re.IGNORECASE)
# The functions of ngspice's expressions that draw random numbers.
_RANDOM = re.compile(r"\b(agauss|gauss|aunif|unif|limit)\s*\(", re.IGNORECASE)
_ASSIGNMENT = re.compile(r"([A-Za-z_]\w*)\s*=")
_PARAM = re.compile(r"^\.param\b", re.IGNORECASE)


class MismatchModelsError(ValueError):
    """A PDK's models don't draw a cell's mismatch as its descriptor says."""


@dataclass(frozen=True)
class Added:
    """A mismatch that the copy adds to a cell's definitions: `parameter`'s
    value times 1 + scale / sqrt(area * parallel) times mm_<parameter>,
    where scale is the coefficient in the netlists' unit of length
    (`AddedMismatch` in pdk.proto) and area the product of the parameters
    of `area`; or, of Ledare's estimate, whose `scale` is None, times 1 +
    mm_<parameter> / sqrt(area * parallel), as a sample's netlist writes
    the coefficient into mm_<parameter> (`MismatchEstimate` in
    estimates.proto)."""

    parameter: str
    area: tuple[str, ...]
    parallel: str
    scale: float | None

    @staticmethod
    def of(
        cell: str, added: simulation_pb2.AddedMismatch, length_unit_m: float
    ) -> Added:
        """`added`, the mismatch of `cell`, its coefficient in % um taken to
        the netlists' unit."""
        names = (added.parameter, added.area, added.parallel)
        coefficient = (
            quantity.value_in(added.coefficient, "%*um")
            if added.HasField("coefficient")
            else 0.0
        )
        if not all(names) or coefficient <= 0 or length_unit_m <= 0:
            raise MismatchModelsError(
                f"{cell}'s added mismatch needs its parameter, area and parallel "
                "count named, a positive coefficient, and the netlists' unit of "
                "length"
            )
        scale = coefficient / 100 * 1e-6 / length_unit_m
        return Added(added.parameter, (added.area,), added.parallel, scale)

    @staticmethod
    def estimated(name: str, mismatch: estimate_part_pb2.MismatchEstimate) -> Added:
        """The form of `mismatch`, Ledare's estimate `name`, whose
        coefficient each instance gives, so that the copy doesn't read
        it."""
        names = (mismatch.cell, mismatch.parameter, mismatch.parallel)
        if not all(names) or not mismatch.area or not all(mismatch.area):
            raise MismatchModelsError(
                f"{name} needs its cell, its parameter, the parameters of its "
                "area and its parallel count named"
            )
        return Added(mismatch.parameter, tuple(mismatch.area), mismatch.parallel, None)


@dataclass(frozen=True)
class Restored:
    """A mismatch that the PDK publishes but that its models set to 0,
    which the copy puts back as the PDK's other models draw it: the
    definition's `parameter=0` becomes 0.7071 * pair / sqrt(parallel *
    area) * mm_<parameter>, where pair is the pair's coefficient in the
    netlists' unit of length, `pair_um` times `um`, and area the product of
    the parameters of `area` (`RestoredMismatch` in pdk.proto)."""

    parameter: str
    area: tuple[str, ...]
    parallel: str
    # The pair's coefficient, in um, as the PDK gives it.
    pair_um: float
    # A micrometre in the netlists' unit of length.
    um: float

    @staticmethod
    def of(
        cell: str, restored: simulation_pb2.RestoredMismatch, length_unit_m: float
    ) -> Restored:
        """`restored`, the mismatch of `cell`, in netlists whose unit of
        length is `length_unit_m`."""
        names = (restored.parameter, restored.parallel)
        pair_um = (
            quantity.value_in(restored.pair_coefficient, "um")
            if restored.HasField("pair_coefficient")
            else 0.0
        )
        if (
            not all(names)
            or not restored.area
            or not all(restored.area)
            or pair_um <= 0
            or length_unit_m <= 0
        ):
            raise MismatchModelsError(
                f"{cell}'s restored mismatch needs its parameter, area and "
                "parallel count named, a positive coefficient, and the netlists' "
                "unit of length"
            )
        return Restored(
            restored.parameter,
            tuple(restored.area),
            restored.parallel,
            pair_um,
            1e-6 / length_unit_m,
        )

    def expression(self) -> str:
        """The value that replaces the parameter's 0, as GF180MCU's Xyce
        models write theirs, `0.7071*par_r*1e-06/sqrt(par*(r_l)*(r_w))`,
        times mm_<parameter>."""
        area = "*".join([self.parallel, *(f"({each})" for each in self.area)])
        return (
            f"{_UNIT_OF_PAIR}*{self.pair_um:.6g}*{self.um:.6g}/sqrt({area})"
            f"*mm_{self.parameter.lower()}"
        )


# A unit's coefficient over a pair's, 1 / sqrt(2), to the four digits that
# GF180MCU's Xyce models write it with.
_UNIT_OF_PAIR = "0.7071"

# A .param line's value that the copy can multiply: one quoted or braced
# expression, or a bare one without spaces, and nothing after it.
_VALUE = re.compile(r"'[^']*'|\{[^{}]*\}|[^\s'{}$]+")


@dataclass(frozen=True)
class _Line:
    """A line of a model file, and the columns, from and to, of what ngspice
    reads of it as a part of a card that isn't a comment (`_lines`,
    model_cards.Line.span), or None where it reads none of it, which the copy
    searches and rewrites alone."""

    text: str
    span: tuple[int, int] | None

    @property
    def code(self) -> str:
        """What ngspice reads of the line: "" of a comment or a blank line."""
        return self.text[self.span[0] : self.span[1]] if self.span else ""

    def replaced(self, code: str, blanks: bool = True) -> _Line:
        """The line with `code` for what ngspice reads of it, before its
        end-of-line comment, if any, and the blanks that end it, unless
        `blanks` is False and it has no comment."""
        assert self.span is not None
        begin, end = self.span
        rest = self.text[end:]
        if not blanks and not rest.strip():
            rest = ""
        return _Line(f"{self.text[:begin]}{code}{rest}", (begin, begin + len(code)))

    def extended(self, words: str) -> _Line:
        """The line with `words` after what ngspice reads of it: before its
        end-of-line comment, if any, else at its end, after its blanks."""
        assert self.span is not None
        rest = self.text[self.span[1] :]
        if not rest.strip():
            return _Line(f"{self.text.rstrip()} {words}", self.span)
        return self.replaced(f"{self.code} {words}")


def _added(lines: list[_Line], cell: str, added: Added) -> list[_Line]:
    """The lines of a definition of `cell`, its parameter's one assignment
    on a .param line times the added mismatch. Its count of units must be
    declared on the .subckt line and used nowhere else, as a sample's
    netlist sets it beside `m`."""
    name = added.parameter.lower()
    assignment = re.compile(
        rf"^(\.param\s+{re.escape(name)}\s*=\s*)(\S.*?)\s*$", re.IGNORECASE
    )
    found = [i for i, line in enumerate(lines) if assignment.match(line.code)]
    if len(found) != 1:
        raise MismatchModelsError(
            f"a definition of {cell} assigns {added.parameter} on {len(found)} "
            "lines of its own; its added mismatch needs one"
        )
    if not re.search(
        rf"\b{re.escape(added.parallel)}\s*=", lines[0].code, re.IGNORECASE
    ):
        raise MismatchModelsError(
            f"a definition of {cell} doesn't declare {added.parallel}, which "
            "counts its units for its added mismatch"
        )
    parallel = re.compile(rf"\b{re.escape(added.parallel)}\b", re.IGNORECASE)
    using = next((line.code for line in lines[1:] if parallel.search(line.code)), None)
    if using is not None:
        raise MismatchModelsError(
            f"a definition of {cell} uses {added.parallel}, which a sample's netlist "
            f"sets to count the units of its added mismatch: {using.strip()}"
        )
    for each in added.area:
        area = re.compile(rf"\b{re.escape(each)}\s*=", re.IGNORECASE)
        if not any(area.search(line.code) for line in lines):
            raise MismatchModelsError(
                f"a definition of {cell} doesn't assign {each}, of the area of "
                "its added mismatch"
            )
    (index,) = found
    match = assignment.match(lines[index].code)
    assert match is not None
    head, value = match.groups()
    if not _VALUE.fullmatch(value):
        raise MismatchModelsError(
            f"a definition of {cell} assigns {added.parameter} as more than one "
            f"expression, which its added mismatch can't multiply: "
            f"{lines[index].text}"
        )
    # Within the value's quotes or braces, if any: a bare one takes quotes.
    quoted = (value[0], value[-1]) in (("'", "'"), ("{", "}"))
    opening, closing = (value[0], value[-1]) if quoted else ("'", "'")
    inner = value[1:-1] if quoted else value
    area = "*".join([*added.area, added.parallel])
    if added.scale is None:
        factor = f"(1+mm_{name}/sqrt({area}))"
    else:
        factor = f"(1+{added.scale:.6g}/sqrt({area})*mm_{name})"
    out = list(lines)
    out[index] = lines[index].replaced(
        f"{head}{opening}({inner})*{factor}{closing}", blanks=False
    )
    return out


def _restored(lines: list[_Line], cell: str, restored: Restored) -> list[_Line]:
    """The lines of a definition of `cell`, its parameter's one assignment,
    to 0, replaced by the restored mismatch (`Restored.expression`). The
    definition must use the parameter elsewhere, assign each parameter of
    its area, and declare its count of units on the .subckt line and use
    it nowhere else, as a sample's netlist sets it beside `m`."""
    name = restored.parameter.lower()
    assignment = re.compile(
        rf"(?<![\w.]){re.escape(name)}\s*=\s*('[^']*'|\{{[^{{}}]*\}}|[^\s'{{}}]+)",
        re.IGNORECASE,
    )
    found = [
        (i, match)
        for i, line in enumerate(lines)
        for match in assignment.finditer(line.code)
    ]
    if len(found) != 1:
        raise MismatchModelsError(
            f"a definition of {cell} assigns {restored.parameter} {len(found)} "
            "times; its restored mismatch needs one"
        )
    ((index, match),) = found
    value = match.group(1).strip("'{}").strip()
    try:
        zero = float(value) == 0
    except ValueError:
        zero = False
    if not zero:
        raise MismatchModelsError(
            f"a definition of {cell} sets {restored.parameter} to {match.group(1)}, "
            "not 0, which its restored mismatch would replace"
        )
    used = re.compile(rf"\b{re.escape(name)}\b", re.IGNORECASE)
    if sum(len(used.findall(line.code)) for line in lines) < 2:
        raise MismatchModelsError(
            f"a definition of {cell} doesn't use {restored.parameter}, which its "
            "restored mismatch sets"
        )
    parallel = re.compile(rf"\b{re.escape(restored.parallel)}\b", re.IGNORECASE)
    declared = re.compile(rf"\b{re.escape(restored.parallel)}\s*=", re.IGNORECASE)
    if not declared.search(lines[0].code):
        raise MismatchModelsError(
            f"a definition of {cell} doesn't declare {restored.parallel}, which "
            "counts its units for its restored mismatch"
        )
    if sum(len(parallel.findall(line.code)) for line in lines) > 1:
        # Its declaration is one; another is in this line, or on the
        # .subckt line beside it.
        using = next(
            (line.code for line in lines[1:] if parallel.search(line.code)),
            lines[0].code,
        )
        raise MismatchModelsError(
            f"a definition of {cell} uses {restored.parallel}, which a sample's "
            f"netlist sets to count the units of its restored mismatch: "
            f"{using.strip()}"
        )
    for each in restored.area:
        area = re.compile(rf"\b{re.escape(each)}\s*=", re.IGNORECASE)
        if not any(area.search(line.code) for line in lines):
            raise MismatchModelsError(
                f"a definition of {cell} doesn't assign {each}, of the area of "
                "its restored mismatch"
            )
    out = list(lines)
    code = lines[index].code
    out[index] = lines[index].replaced(
        f"{code[: match.start()]}{name}='{restored.expression()}'{code[match.end() :]}"
    )
    return out


def _arguments(text: str, start: int) -> tuple[list[str], int]:
    """The comma-separated arguments of the call whose "(" is at
    `start` - 1, and the index after its ")"."""
    depth, arguments, begin = 0, [], start
    for index in range(start, len(text)):
        char = text[index]
        if char == "(":
            depth += 1
        elif char == ")":
            if depth == 0:
                arguments.append(text[begin:index].strip())
                return arguments, index + 1
            depth -= 1
        elif char == "," and depth == 0:
            arguments.append(text[begin:index].strip())
            begin = index + 1
    raise MismatchModelsError(f"an agauss call without its ')': {text[start:]!r}")


def _dealt(line: _Line, found: set[str]) -> _Line:
    """`line` with each `agauss(mu, alpha, n)` replaced by its value for
    the standard normal `mm_<name>`, where `name` is the parameter that the
    line assigns it to; the names go into `found`. One assignment with two
    draws would take one value for both, the sum of their spreads rather
    than its root sum of squares, so it is an error."""
    if line.span is None:
        return line
    names: set[str] = set()
    text = line.code
    while (match := _AGAUSS.search(text)) is not None:
        assigned = _ASSIGNMENT.findall(text[: match.start()])
        if not assigned:
            raise MismatchModelsError(
                f"an agauss call outside an assignment: {line.text}"
            )
        name = assigned[-1].lower()
        if name in names:
            raise MismatchModelsError(
                f"{name} draws two agauss in one assignment: {line.text}"
            )
        names.add(name)
        arguments, end = _arguments(text, match.end())
        if len(arguments) != 3:
            raise MismatchModelsError(f"agauss takes three arguments: {line.text}")
        mu, alpha, n = arguments
        found.add(name)
        text = f"{text[: match.start()]}(({mu})+({alpha})/({n})*mm_{name}){text[end:]}"
    return line.replaced(text) if text != line.code else line


def _random(lines: list[_Line]) -> str | None:
    """The first line of `lines` that draws a random number, if any."""
    return next((line.text for line in lines if _RANDOM.search(line.code)), None)


def _definition(
    lines: list[_Line],
    cell: str,
    expected: Sequence[str],
    found: set[str],
    added: Added | Restored | None = None,
) -> list[_Line]:
    """The lines of a definition of `cell` (from its .subckt line to its
    .ends), dealt: each random parameter an instance parameter, declared
    0 on the .subckt line if it has parameters, else on the .param line
    that follows it, which SKY130's subcircuits declare their parameters
    on. Every parameter that the descriptor lists is declared, also one
    that this definition doesn't draw (SKY130's NMOS draws `nfactor` in
    some of its files only), so that every instance can give them all; the
    parameters that it draws go into `found`. With `added`, it adds that
    mismatch, or puts back a `Restored` one, whose parameter is declared
    too, where the models draw none or others."""
    drawn: set[str] = set()
    dealt = [_dealt(line, drawn) for line in lines]
    left = _random(dealt)
    if left is not None:
        raise MismatchModelsError(
            f"a definition of {cell} draws a random number that isn't an "
            f"agauss assignment, which ngspice would draw in the netlist's order: "
            f"{left.strip()}"
        )
    unlisted = drawn - {name.lower() for name in expected}
    if (not drawn and added is None) or unlisted:
        raise MismatchModelsError(
            f"a definition of {cell} draws mismatch for {sorted(drawn)}, but the "
            f"descriptor lists {sorted(expected)}"
        )
    found |= drawn
    names = [*expected, *([added.parameter] if added else [])]
    if isinstance(added, Restored):
        dealt = _restored(dealt, cell, added)
    elif added is not None:
        dealt = _added(dealt, cell, added)
    declared = " ".join(f"mm_{name.lower()}=0" for name in names)
    if "=" in dealt[0].code:
        dealt[0] = dealt[0].extended(declared)
        return dealt
    for index, line in enumerate(dealt[1:], start=1):
        stripped = line.code.strip()
        if _PARAM.match(stripped):
            dealt[index] = line.extended(declared)
            return dealt
        if stripped not in ("", "+"):
            break
    raise MismatchModelsError(f"{cell}'s .subckt line is followed by no .param line")


def _lines(reading: model_cards.Reading) -> list[_Line]:
    """The lines of `reading`'s file, each with what ngspice reads of it as
    a part of a card that isn't a comment."""
    texts = reading.text.split("\n")
    spans: list[tuple[int, int] | None] = [None] * len(texts)
    for card in reading.cards:
        if not card.comment:
            for line in card.lines:
                if reading.own(line):
                    spans[line.number - 1] = line.span
    return [_Line(text, span) for text, span in zip(texts, spans)]


def _whole(reading: model_cards.Reading, start: int, end: int, cell: str) -> None:
    """That the lines of `reading`'s file from index `start` to `end`, a
    definition of `cell`, are of its own cards alone: no include, whose
    cards ngspice inserts into the definition before it joins
    continuations, so that they could draw what the copy doesn't see, no
    card of another file, and no library's section."""
    for card in reading.cards:
        lines = [line for line in card.lines if start <= line.number - 1 < end]
        if not lines or not any(reading.own(line) for line in lines):
            continue
        others = [line for line in card.lines if not reading.own(line)]
        if card.include or others or card.command == ".lib":
            line = (others or lines)[0]
            raise MismatchModelsError(
                f"a definition of {cell} includes a file, or loads a library's "
                "section, whose cards ngspice inserts into it, which the copy "
                f"doesn't see: {line.file}:{line.number}: {card.text}"
            )


def transform(
    reading: model_cards.Reading,
    cells: Mapping[str, Sequence[str]],
    others: Collection[str] = (),
    added: Mapping[str, Added | Restored] = {},
) -> tuple[str, dict[str, set[str]]]:
    """The text of `reading`'s file with the definitions of `cells` (cell
    to its random parameters) dealt, those of the cells in `added` with that mismatch
    added or put back, and the parameters that it draws of each cell that
    it defines. A definition of one of `others`, the cells that the
    descriptor's classes name but doesn't list as varying, that draws a
    random number is an error: it would vary in the netlist's order."""
    lines = _lines(reading)
    out: list[_Line] = []
    defined: dict[str, set[str]] = {}
    by_name = {cell.lower(): (cell, parameters) for cell, parameters in cells.items()}
    adding = {cell.lower(): mismatch for cell, mismatch in added.items()}
    unlisted = {cell.lower(): cell for cell in others}
    cards = [
        card
        for card in reading.cards
        if not card.comment and reading.own(card.lines[0])
    ]
    # The index of the first line that isn't in `out` yet.
    at = 0
    for index, card in enumerate(cards):
        start = card.lines[0].number - 1
        words = card.text.split()
        name = words[1].lower() if card.command == ".subckt" and len(words) > 1 else ""
        listed = by_name.get(name)
        if start < at or (listed is None and name not in unlisted):
            continue
        close = next(
            (
                cards[after].lines[0].number - 1
                for after in range(index + 1, len(cards))
                if cards[after].command == ".ends"
            ),
            None,
        )
        if close is None:
            raise MismatchModelsError(f"{words[1]}'s .subckt has no .ends")
        _whole(reading, start, close, words[1])
        out += lines[at:start]
        at = close
        if listed is None:
            drawing = _random(lines[start:close])
            if drawing is not None:
                raise MismatchModelsError(
                    f"{unlisted[name]}, a cell of the descriptor's classes, draws a "
                    "random number, but the descriptor doesn't list it in "
                    f"mismatch_cells: {drawing.strip()}"
                )
            out += lines[start:close]
            continue
        cell, parameters = listed
        out += _definition(
            lines[start:close],
            cell,
            parameters,
            defined.setdefault(cell, set()),
            adding.get(name),
        )
    out += lines[at:]
    return "\n".join(line.text for line in out), defined


def class_cells(descriptor: pdk_pb2.Pdk) -> list[str]:
    """Every cell that the descriptor's classes name: their MOSFETs',
    resistors', capacitors' and diodes', and the cells that Magic extracts
    capacitors as."""
    found: list[str] = []
    for kind, facts in devices.KINDS.items():
        if facts.classes is None:
            continue
        for device_class in getattr(descriptor, facts.classes):
            match kind:
                case "mosfet":
                    found += [
                        mosfet.cell
                        for mosfet in (device_class.nmos, device_class.pmos)
                        if mosfet.cell
                    ]
                case "pdk_resistor" | "pdk_diode":
                    found.append(device_class.cell)
                case "pdk_capacitor":
                    found += [
                        c for c in (device_class.cell, device_class.extracted_cell) if c
                    ]
                case (
                    "ideal_resistor"
                    | "ideal_capacitor"
                    | "ideal_inductor"
                    | "voltage_source"
                    | "current_source"
                    | "vcvs"
                    | "vccs"
                    | "switch"
                ):
                    pass
                case _:
                    assert_never(kind)
    return found


@dataclass
class Dealing:
    """What the copy of the models deals: the cells that vary, with their
    random parameters, the other cells of the descriptor's classes, which
    must draw nothing, and the cells whose mismatch it adds or puts back
    (`transform`); and what their definitions draw, in the files dealt so
    far."""

    cells: Mapping[str, Sequence[str]]
    others: Collection[str] = ()
    added: Mapping[str, Added | Restored] = field(default_factory=dict)
    drawn: dict[str, set[str]] = field(default_factory=dict)

    @staticmethod
    def of(
        descriptor: pdk_pb2.Pdk,
        simulation: simulation_pb2.Simulation,
        estimated: Sequence[estimate_part_pb2.EstimatePart] = (),
        *,
        length_unit_m: float,
    ) -> Dealing:
        """What `simulation`, the simulator's configuration, lists as varying
        (`Simulation.mismatch_cells`), the cells that Magic extracts
        `descriptor`'s capacitors as alike, the cells of `estimated`,
        Ledare's estimates of a mismatch that the PDK's models don't draw,
        and the other cells of `descriptor`'s classes; the added and
        restored mismatches' coefficients in the netlists' unit of length,
        `length_unit_m` metres, the PDK's cards' facts'."""
        cells = {c.cell: list(c.parameters) for c in simulation.mismatch_cells}
        added: dict[str, Added | Restored] = {}
        for c in simulation.mismatch_cells:
            if c.HasField("added"):
                added[c.cell] = Added.of(c.cell, c.added, length_unit_m)
            elif c.HasField("restored"):
                added[c.cell] = Restored.of(c.cell, c.restored, length_unit_m)
        for estimate in estimated:
            if estimate.WhichOneof("fills") != "mismatch":
                raise MismatchModelsError(
                    f"{estimate.name} estimates no mismatch, which the copy of "
                    "the models would vary"
                )
            cell = estimate.mismatch.cell
            if cell in cells:
                raise MismatchModelsError(
                    f"{estimate.name} estimates the mismatch of {cell}, which the "
                    "descriptor lists as varying (mismatch_cells): the PDK's own "
                    "wins, and the estimate goes"
                )
            cells[cell] = []
            added[cell] = Added.estimated(estimate.name, estimate.mismatch)
        # The cell that Magic extracts a capacitor as varies as the capacitor.
        for capacitor in descriptor.capacitor_classes:
            if capacitor.extracted_cell and capacitor.cell in added:
                cells.setdefault(capacitor.extracted_cell, [])
                added[capacitor.extracted_cell] = added[capacitor.cell]
        others = sorted(set(class_cells(descriptor)) - set(cells))
        return Dealing(cells, others, added)

    def deal(self, reading: model_cards.Reading) -> str | None:
        """The text of `reading`'s file, a model file, with the definitions
        of the cells dealt (see `transform`), or None where that changes
        nothing."""
        dealt, found = transform(reading, self.cells, self.others, self.added)
        for cell, parameters in found.items():
            self.drawn.setdefault(cell, set()).update(parameters)
        return dealt if dealt != reading.text else None

    def check(self) -> None:
        """That the files dealt define each cell that varies, and draw each
        of its parameters."""
        for cell, parameters in self.cells.items():
            never = sorted(
                {p.lower() for p in parameters} - self.drawn.get(cell, set())
            )
            if cell not in self.drawn:
                raise MismatchModelsError(f"no file defines {cell}")
            if never:
                raise MismatchModelsError(
                    f"no definition of {cell} draws {', '.join(never)}, which the "
                    "descriptor lists"
                )
