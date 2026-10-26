"""A copy of a PDK's models that takes its mismatch from each instance.

A PDK's models draw each device's mismatch with `agauss`, from ngspice's
one sequence of random numbers, in the order in which the netlist's devices
are expanded: a layout that adds, removes or reorders a finger deals the
same numbers to other devices. So Ledare deals them itself (see
ic/ledare/sim/mismatch.py), and simulates its Monte Carlo samples with this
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
`mm_c_c0`. Every other file is copied as it is. So that a new version of a
PDK that draws its mismatch otherwise fails here rather than in the
netlist's order again, these are errors: a definition of a listed cell
whose random parameters aren't the ones listed, that draws with another
function (`gauss`, `aunif`, `unif`, `limit`), or with two `agauss` in one
assignment; a listed cell that no file defines, or a parameter that none
draws; a definition of a cell with an added mismatch that doesn't assign
its parameter once, its area or its count of units; and a definition of
any other cell that the descriptor's classes name (`extracted_cell` too)
that draws a random number.

    mismatch_models --descriptor=<pdk>.textproto --root=<PDK_ROOT's
        directory> --variant=<pdk> --output=<directory>
"""

from __future__ import annotations

import argparse
import re
import shutil
import sys
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.pdk import pdk_pb2

_AGAUSS = re.compile(r"agauss\s*\(", re.IGNORECASE)
# The functions of ngspice's expressions that draw random numbers.
_RANDOM = re.compile(r"\b(agauss|gauss|aunif|unif|limit)\s*\(", re.IGNORECASE)
_ASSIGNMENT = re.compile(r"([A-Za-z_]\w*)\s*=")
_SUBCKT = re.compile(r"^\.subckt\s+(\S+)", re.IGNORECASE)
_ENDS = re.compile(r"^\.ends\b", re.IGNORECASE)
_PARAM = re.compile(r"^\.param\b", re.IGNORECASE)


class MismatchModelsError(ValueError):
    """A PDK's models don't draw a cell's mismatch as its descriptor says."""


@dataclass(frozen=True)
class Added:
    """A mismatch that the copy adds to a cell's definitions: `parameter`'s
    value times 1 + scale / sqrt(area * parallel) times mm_<parameter>,
    where scale is the coefficient in the netlists' unit of length
    (`AddedMismatch` in pdk.proto)."""

    parameter: str
    area: str
    parallel: str
    scale: float

    @staticmethod
    def of(cell: str, added: pdk_pb2.AddedMismatch, length_unit_m: float) -> Added:
        """`added`, the mismatch of `cell`, its coefficient in % um taken to
        the netlists' unit."""
        names = (added.parameter, added.area, added.parallel)
        if not all(names) or added.coefficient_percent_um <= 0 or length_unit_m <= 0:
            raise MismatchModelsError(
                f"{cell}'s added mismatch needs its parameter, area and parallel "
                "count named, a positive coefficient, and the netlists' unit of "
                "length"
            )
        scale = added.coefficient_percent_um / 100 * 1e-6 / length_unit_m
        return Added(added.parameter, added.area, added.parallel, scale)


# A .param line's value that the copy can multiply: one quoted or braced
# expression, or a bare one without spaces, and nothing after it.
_VALUE = re.compile(r"'[^']*'|\{[^{}]*\}|[^\s'{}$]+")


def _added(lines: list[str], cell: str, added: Added) -> list[str]:
    """The lines of a definition of `cell`, its parameter's one assignment
    on a .param line times the added mismatch. Its count of units must be
    declared on the .subckt line and used nowhere else, as a sample's
    netlist sets it beside `m`."""
    name = added.parameter.lower()
    assignment = re.compile(
        rf"^(\.param\s+{re.escape(name)}\s*=\s*)(\S.*?)\s*$", re.IGNORECASE
    )
    found = [
        i for i, line in enumerate(lines) if _code(line) and assignment.match(line)
    ]
    if len(found) != 1:
        raise MismatchModelsError(
            f"a definition of {cell} assigns {added.parameter} on {len(found)} "
            "lines of its own; its added mismatch needs one"
        )
    if not re.search(rf"\b{re.escape(added.parallel)}\s*=", lines[0], re.IGNORECASE):
        raise MismatchModelsError(
            f"a definition of {cell} doesn't declare {added.parallel}, which "
            "counts its units for its added mismatch"
        )
    parallel = re.compile(rf"\b{re.escape(added.parallel)}\b", re.IGNORECASE)
    using = next(
        (line for line in lines[1:] if _code(line) and parallel.search(line)), None
    )
    if using is not None:
        raise MismatchModelsError(
            f"a definition of {cell} uses {added.parallel}, which a sample's netlist "
            f"sets to count the units of its added mismatch: {using.strip()}"
        )
    area = re.compile(rf"\b{re.escape(added.area)}\s*=", re.IGNORECASE)
    if not any(_code(line) and area.search(line) for line in lines):
        raise MismatchModelsError(
            f"a definition of {cell} doesn't assign {added.area}, the area of "
            "its added mismatch"
        )
    (index,) = found
    match = assignment.match(lines[index])
    assert match is not None
    head, value = match.groups()
    if not _VALUE.fullmatch(value):
        raise MismatchModelsError(
            f"a definition of {cell} assigns {added.parameter} as more than one "
            f"expression, which its added mismatch can't multiply: {lines[index]}"
        )
    # Within the value's quotes or braces, if any: a bare one takes quotes.
    quoted = (value[0], value[-1]) in (("'", "'"), ("{", "}"))
    opening, closing = (value[0], value[-1]) if quoted else ("'", "'")
    inner = value[1:-1] if quoted else value
    factor = f"(1+{added.scale:.6g}/sqrt({added.area}*{added.parallel})*mm_{name})"
    out = list(lines)
    out[index] = f"{head}{opening}({inner})*{factor}{closing}"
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


def _code(line: str) -> bool:
    """Whether `line` is SPICE rather than a comment."""
    return not line.strip().startswith("*")


def _dealt(line: str, found: set[str]) -> str:
    """`line` with each `agauss(mu, alpha, n)` replaced by its value for
    the standard normal `mm_<name>`, where `name` is the parameter that the
    line assigns it to; the names go into `found`. One assignment with two
    draws would take one value for both, the sum of their spreads rather
    than its root sum of squares, so it is an error."""
    if not _code(line):
        return line
    names: set[str] = set()
    while (match := _AGAUSS.search(line)) is not None:
        assigned = _ASSIGNMENT.findall(line[: match.start()])
        if not assigned:
            raise MismatchModelsError(f"an agauss call outside an assignment: {line}")
        name = assigned[-1].lower()
        if name in names:
            raise MismatchModelsError(
                f"{name} draws two agauss in one assignment: {line}"
            )
        names.add(name)
        arguments, end = _arguments(line, match.end())
        if len(arguments) != 3:
            raise MismatchModelsError(f"agauss takes three arguments: {line}")
        mu, alpha, n = arguments
        found.add(name)
        line = f"{line[: match.start()]}(({mu})+({alpha})/({n})*mm_{name}){line[end:]}"
    return line


def _random(lines: list[str]) -> str | None:
    """The first line of `lines` that draws a random number, if any."""
    return next((line for line in lines if _code(line) and _RANDOM.search(line)), None)


def _definition(
    lines: list[str],
    cell: str,
    expected: Sequence[str],
    found: set[str],
    added: Added | None = None,
) -> list[str]:
    """The lines of a definition of `cell` (from its .subckt line to its
    .ends), dealt: each random parameter an instance parameter, declared
    0 on the .subckt line if it has parameters, else on the .param line
    that follows it, which SKY130's subcircuits declare their parameters
    on. Every parameter that the descriptor lists is declared, also one
    that this definition doesn't draw (SKY130's NMOS draws `nfactor` in
    some of its files only), so that every instance can give them all; the
    parameters that it draws go into `found`. With `added`, it adds that
    mismatch, whose parameter is declared too, where the models draw none
    or others."""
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
    if added is not None:
        dealt = _added(dealt, cell, added)
    declared = " ".join(f"mm_{name.lower()}=0" for name in names)
    if "=" in dealt[0]:
        dealt[0] = f"{dealt[0].rstrip()} {declared}"
        return dealt
    for index, line in enumerate(dealt[1:], start=1):
        stripped = line.strip()
        if _PARAM.match(stripped):
            dealt[index] = f"{line.rstrip()} {declared}"
            return dealt
        if stripped not in ("", "+"):
            break
    raise MismatchModelsError(f"{cell}'s .subckt line is followed by no .param line")


def transform(
    text: str,
    cells: Mapping[str, Sequence[str]],
    others: Collection[str] = (),
    added: Mapping[str, Added] = {},
) -> tuple[str, dict[str, set[str]]]:
    """`text` with the definitions of `cells` (cell to its random
    parameters) dealt, those of the cells in `added` with that mismatch
    added, and the parameters that it draws of each cell that it defines. A
    definition of one of `others`, the cells that the descriptor's classes
    name but doesn't list as varying, that draws a random number is an
    error: it would vary in the netlist's order."""
    lines = text.split("\n")
    out: list[str] = []
    defined: dict[str, set[str]] = {}
    index = 0
    by_name = {cell.lower(): (cell, parameters) for cell, parameters in cells.items()}
    adding = {cell.lower(): mismatch for cell, mismatch in added.items()}
    unlisted = {cell.lower(): cell for cell in others}
    while index < len(lines):
        match = _SUBCKT.match(lines[index].strip())
        name = match.group(1).lower() if match else ""
        listed = by_name.get(name)
        if listed is None and name not in unlisted:
            out.append(lines[index])
            index += 1
            continue
        end = index + 1
        while end < len(lines) and not _ENDS.match(lines[end].strip()):
            end += 1
        if end == len(lines):
            raise MismatchModelsError(
                f"{match.group(1) if match else ''}'s .subckt has no .ends"
            )
        if listed is None:
            drawing = _random(lines[index:end])
            if drawing is not None:
                raise MismatchModelsError(
                    f"{unlisted[name]}, a cell of the descriptor's classes, draws a "
                    "random number, but the descriptor doesn't list it in "
                    f"mismatch_cells: {drawing.strip()}"
                )
            out += lines[index:end]
            index = end
            continue
        cell, parameters = listed
        out += _definition(
            lines[index:end],
            cell,
            parameters,
            defined.setdefault(cell, set()),
            adding.get(name),
        )
        index = end
    return "\n".join(out), defined


def _models(root: Path, variant: str) -> list[Path]:
    """The model files of `variant` under `root`: its ngspice setup and its
    libraries' SPICE files, as the PDK's `<variant>_simulation` has them."""
    return sorted(
        path
        for pattern in (
            f"{variant}/libs.tech/ngspice/**/*",
            f"{variant}/libs.ref/*/spice/**/*",
        )
        for path in root.glob(pattern)
        if path.is_file()
    )


def copy(
    root: Path,
    variant: str,
    output: Path,
    cells: Mapping[str, Sequence[str]],
    others: Collection[str] = (),
    added: Mapping[str, Added] = {},
) -> None:
    """Copies the PDK's root marker and the model files of `variant` under
    `root` to `output`, with the definitions of `cells` dealt, those of the
    cells in `added` (which `cells` lists too) with that mismatch added,
    and checks that those of `others` draw nothing (see `transform`)."""
    output.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(root / "PDK_ROOT", output / "PDK_ROOT")
    drawn: dict[str, set[str]] = {}
    named = [*cells, *others]
    for path in _models(root, variant):
        target = output / path.relative_to(root)
        target.parent.mkdir(parents=True, exist_ok=True)
        text = path.read_bytes().decode("utf-8", errors="surrogateescape")
        if any(re.search(rf"\.subckt\s+{re.escape(c)}\b", text, re.I) for c in named):
            dealt, found = transform(text, cells, others, added)
            for cell, parameters in found.items():
                drawn.setdefault(cell, set()).update(parameters)
            target.write_bytes(dealt.encode("utf-8", errors="surrogateescape"))
        else:
            shutil.copyfile(path, target)
    for cell, parameters in cells.items():
        never = sorted({p.lower() for p in parameters} - drawn.get(cell, set()))
        if cell not in drawn:
            raise MismatchModelsError(f"no file defines {cell}")
        if never:
            raise MismatchModelsError(
                f"no definition of {cell} draws {', '.join(never)}, which the "
                "descriptor lists"
            )


def class_cells(descriptor: pdk_pb2.Pdk) -> list[str]:
    """Every cell that the descriptor's classes name: their MOSFETs',
    resistors' and capacitors', and the cells that Magic extracts
    capacitors as."""
    found: list[str] = []
    for device_class in descriptor.device_classes:
        for mosfet in (device_class.nmos, device_class.pmos):
            if mosfet.cell:
                found.append(mosfet.cell)
    found += [c.cell for c in descriptor.resistor_classes]
    for capacitor in descriptor.capacitor_classes:
        found += [c for c in (capacitor.cell, capacitor.extracted_cell) if c]
    return found


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--descriptor", required=True)
    parser.add_argument("--root", required=True)
    parser.add_argument("--variant", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args(argv)
    descriptor = text_format.Parse(Path(args.descriptor).read_text(), pdk_pb2.Pdk())
    simulation = descriptor.simulation
    cells = {c.cell: list(c.parameters) for c in simulation.mismatch_cells}
    added = {
        c.cell: Added.of(c.cell, c.added, simulation.length_unit_m)
        for c in simulation.mismatch_cells
        if c.HasField("added")
    }
    # The cell that Magic extracts a capacitor as varies as the capacitor.
    for capacitor in descriptor.capacitor_classes:
        if capacitor.extracted_cell and capacitor.cell in added:
            cells.setdefault(capacitor.extracted_cell, [])
            added[capacitor.extracted_cell] = added[capacitor.cell]
    others = sorted(set(class_cells(descriptor)) - set(cells))
    copy(Path(args.root), args.variant, Path(args.output), cells, others, added)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
