# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The bins of the models of each MOSFET cell of a PDK's descriptor, as
its simulations load them, for the device sizes' check
(ledare/signoff/device_sizes/device_sizes.rs): a build step, `pdk_model_bins`
(model_bins.bzl), which reads Ledare's copy of the PDK's models,
`<pdk>_models` (models.py), which the simulations include, and writes
`<pdk>_model_bins.binpb` (model_bins.proto), so that no copy of the bins
is in the repository and an edit that changes none of them reruns nothing
that reads them (decisions/pdks_and_tools.md, "A program reads the part of
a PDK's file that it needs, ...").

    model_bins --descriptor=<pdk>.binpb --simulation=<pdk>_simulation.binpb
        --models=<the copy's directory> --output=<pdk>_model_bins.binpb

It reads what each simulation that the descriptor sets up includes: its
`includes`, and the file of each of its `always` sections and of each
MOSFET corner's sections with each of its passive corners'
(`section_files.section_file`), in which the copy has made every `.lib`
reference an `.include`, as one deck that includes them in order, whose
cards ngspice's own reader reads, with every file that they include
(model_cards.py): of each simulation, the cards of the kinds that it
reads, subcircuits', models', options' and the transistors and instances
that subcircuits hold. Of each cell, it follows the instances of its
subcircuit, where the models define one, to the transistor that it
holds, and takes the bins of that transistor's model as ngspice does:
each `.model` named the model's name, a "." and digits, that gives all
four of `lmin`, `lmax`, `wmin` and `wmax`, holding a size within 1 nm of
either end (`INPgetModBin` in its inpgmod.c); a model of the name alone
is unbinned. In HSPICE or Spectre compatibility, which a descriptor's
`spiceinit` selects (`ngbehavior`, as ngspice reads it in its
inpcompat.c: "hs" or "spe" in it, PSpice's "ps" cancelling "hs"),
ngspice first keeps of a subcircuit's own models only those whose bounds
hold its instance's sizes, from the least up to below the most
(subckt.c), so that a bin among the cell's subcircuit's own models holds
the sizes below its most alone, and one outside it those within the
tolerance.

What it can't take as ngspice would is an error, rather than bins that
would hold the wrong sizes: a cell that no model or subcircuit defines, or
whose subcircuit holds no transistor or more than one; an instance on the
way that doesn't pass the cell's `w` and `l` on unchanged; a bin among the
models of a subcircuit that the cell's places; a bin's bound that isn't a
number; two definitions that differ of a subcircuit or a model that a cell
reaches; a cell's bins that differ between simulations, which the check
would have to hold by corner; a `scale` option other than the
descriptor's unit of length, by which ngspice scales an instance's sizes
before it bins them; a setup or a transistor that would have ngspice bin
a transistor by the width of all its fingers; PSpice compatibility, in
which ngspice rewrites cards in ways that it doesn't follow; a `.lib` or
`.endl` card, which the copy keeps only in a library's own file, and any
other card by which ngspice changes which models a simulation loads
(`_UNFOLLOWED`: `.libsave`, `.if` and its branches, `.cmodel`); a card of
a file outside the copy's root, and a file that the descriptor names that
isn't there; and what the reader refuses, and ngspice can't read, of any
model file, as an include of a file that isn't there. A bin's
width is a finger's: the check holds each finger to it, as ngspice bins
it where the netlist writes each finger as a device (`fingers_as_devices`)
or divides an instance's `w` by its `nf` (`wnflag`, by default in HSPICE
or Spectre compatibility, `INPgetModBin`), which the PDKs' conformance
suite simulates at the widest bin's edge
(ledare/pdk/conformance_test.py).
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from decimal import ROUND_CEILING, ROUND_FLOOR, Decimal, InvalidOperation
from pathlib import Path

from ledare.pdk import model_bins_pb2, pdk_pb2, section_files
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models import model_cards
from ledare.toolbox.spice import card_format_pb2


class BinsError(ValueError):
    """Model files whose bins Ledare can't take as ngspice would."""


# SPICE's scale factors, as ngspice reads a number's suffix.
_SCALES = {
    "t": Decimal("1e12"),
    "g": Decimal("1e9"),
    "meg": Decimal("1e6"),
    "k": Decimal("1e3"),
    "mil": Decimal("25.4e-6"),
    "m": Decimal("1e-3"),
    "u": Decimal("1e-6"),
    "n": Decimal("1e-9"),
    "p": Decimal("1e-12"),
    "f": Decimal("1e-15"),
}
_NUMBER = re.compile(
    r"([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(meg|mil|[tgkmunpf])?", re.IGNORECASE
)
# How far ngspice takes a size beyond a bin's end as within it, in nm
# (`is_equal` in its inpgmod.c), where it bins by the bounds alone.
_TOLERANCE_NM = Decimal(1)
# The bounds of a bin, as a model names them.
_BOUNDS = ("lmin", "lmax", "wmin", "wmax")
# The cards that the extraction reads, by how their text begins: the
# subcircuits', the models' and the options', the transistors and the
# subcircuits' instances that a subcircuit holds, and a library's section's,
# which it refuses. The reader gives no other (model_cards.read).
_KINDS = (".subckt", ".ends", ".model", ".option", ".lib", ".endl", "m", "x")
# The cards by which ngspice changes which models a simulation loads, which the
# extraction doesn't follow, by how their text begins, as ngspice tells them,
# case aside: a library's section that `.lib` or `.libsave` loads, a branch of
# `.if`, `.elseif` and `.else` that `.endif` ends, which ngspice keeps one of
# (inp.c, `inp_dot_if`), and `.cmodel`, which ngspice makes a `.model` of
# (inpcom.c). An include is expanded where it stands, and the reader refuses a
# `.control` section and a `.macro` (model_cards.py).
_UNFOLLOWED = (".lib", ".endl", ".if", ".else", ".endif", ".cmodel")


def number(text: str) -> Decimal:
    """`text`, a SPICE number, with its scale's suffix if any. Raises a
    BinsError where it isn't one, as an expression isn't."""
    match = _NUMBER.fullmatch(text.strip())
    if match is None:
        raise BinsError(f"{text!r} isn't a number")
    try:
        value = Decimal(match.group(1))
    except InvalidOperation as error:
        raise BinsError(f"{text!r} isn't a number") from error
    suffix = match.group(2)
    return value * _SCALES[suffix.lower()] if suffix else value


def _number(text: str, where: str) -> Decimal:
    """`text` as a number (`number`), whose error names `where`."""
    try:
        return number(text)
    except BinsError as error:
        raise BinsError(f"{where}: {error}") from error


def _parameters(tokens: Sequence[str]) -> dict[str, str]:
    """`tokens`' parameters, `name=value`, by the name in lower case, each
    value as written."""
    named: dict[str, str] = {}
    for token in tokens:
        name, equals, value = token.partition("=")
        if equals:
            named[name.lower()] = value
    return named


def _tokens(card: str, model: bool = False) -> list[str]:
    """The tokens of `card`, each `name = value` as one, `name=value`, and
    of a model's card, its parameters out of their parentheses."""
    if model:
        card = card.replace("(", " ").replace(")", " ")
    return re.sub(r"\s*=\s*", "=", card).split()


def _passes(value: str | None, name: str) -> bool:
    """Whether parameter `value` of an instance is its subcircuit's
    parameter `name`, as written, with or without quotes or braces."""
    return value is not None and value.strip("'\"{} ").lower() == name


@dataclass(frozen=True)
class _Instance:
    """A transistor ("m") or a subcircuit's instance ("x") within a
    subcircuit: what it names, a model or a subcircuit, in lower case;
    whether it passes on its subcircuit's `w` and `l` unchanged; and its
    `wnflag`, as written, or None where it gives none."""

    kind: str
    name: str
    passes: bool
    wnflag: str | None


# A model's bounds, in metres, `lmin`, `lmax`, `wmin` and `wmax`, or None
# where it lacks one.
_Bounds = tuple[Decimal, ...] | None


@dataclass
class _Unit:
    """What a file or a set of them defines and includes: each definition
    of each subcircuit, by its name, its instances; each of each model, by
    the subcircuit whose own model it is, or None outside any, and the
    model's name, as each subcircuit's models are its own, its bounds; each
    definition with the file that it is first in. Also each `scale` and
    `wnflag` option. Names are in lower case."""

    subcircuits: dict[str, dict[tuple[_Instance, ...], str]] = field(
        default_factory=dict
    )
    models: dict[tuple[str | None, str], dict[_Bounds, str]] = field(
        default_factory=dict
    )
    scales: list[Decimal] = field(default_factory=list)
    wnflags: list[Decimal] = field(default_factory=list)


def _one[T](defined: Mapping[T, str], name: str) -> T:
    """The definition of `name`, of `defined`, its definitions, which
    must be one."""
    if len(defined) > 1:
        places = ", ".join(sorted(set(defined.values())))
        raise BinsError(f"two definitions of {name} that differ, in {places}")
    (value,) = defined
    return value


def parse(cards: Iterable[model_cards.Card], root: Path) -> _Unit:
    """What `cards`, of the files of the copy under `root` that a
    simulation includes (`model_cards.read`), define. Raises a BinsError
    where a card is of a file outside the root."""
    unit = _Unit()
    subcircuit: str | None = None
    instances: list[_Instance] = []
    path = ""
    # Each file of the cards, relative to the root.
    within: dict[Path, str] = {}
    for found in cards:
        if found.comment:
            continue
        for line in found.lines:
            if line.file not in within:
                if not line.file.is_relative_to(root):
                    raise BinsError(
                        f"a simulation includes {line.file}, which is outside the "
                        "copy of the PDK's models"
                    )
                within[line.file] = line.file.relative_to(root).as_posix()
        path = within[found.file]
        card = found.text
        command = card.split(None, 1)[0].lower()
        words = card.split()
        if command in (".lib", ".endl"):
            raise BinsError(
                f"{path}: a {command} card, which the copy of the models keeps "
                "only in a library's own file, which no simulation includes whole"
            )
        if command.startswith(_UNFOLLOWED):
            raise BinsError(
                f"{path}: a {command} card, by which ngspice changes which models "
                f"a simulation loads, as the extraction doesn't follow: {card}"
            )
        if command in (".option", ".options"):
            named = _parameters(_tokens(card)[1:])
            for option, values in (("scale", unit.scales), ("wnflag", unit.wnflags)):
                if option in named:
                    values.append(_number(named[option], f"{path}: {option}"))
        elif command == ".subckt":
            if len(words) < 2:
                raise BinsError(f"{path}: a .subckt without its name")
            if subcircuit is not None:
                raise BinsError(f"{path}: a subcircuit within {subcircuit}")
            subcircuit = words[1].lower()
            instances = []
        elif command == ".ends":
            if subcircuit is None:
                raise BinsError(f"{path}: a .ends outside a subcircuit")
            unit.subcircuits.setdefault(subcircuit, {}).setdefault(
                tuple(instances), path
            )
            subcircuit = None
        elif command == ".model":
            tokens = _tokens(card, model=True)
            if len(tokens) < 3:
                raise BinsError(f"{path}: a .model without its type: {card}")
            named = _parameters(tokens[3:])
            bounds = (
                tuple(_number(named[b], f"{path}: {tokens[1]}") for b in _BOUNDS)
                if all(bound in named for bound in _BOUNDS)
                else None
            )
            key = (subcircuit, tokens[1].lower())
            unit.models.setdefault(key, {}).setdefault(bounds, path)
        elif subcircuit is not None and command[0] in "mx":
            # Its name, its nodes and what it names, then its parameters.
            tokens = _tokens(card)
            first = next((i for i, t in enumerate(tokens) if "=" in t), len(tokens))
            named = _parameters(tokens[first:])
            instances.append(
                _Instance(
                    command[0],
                    tokens[first - 1].lower(),
                    _passes(named.get("w"), "w") and _passes(named.get("l"), "l"),
                    named.get("wnflag"),
                )
            )
    if subcircuit is not None:
        raise BinsError(f"{path}: subcircuit {subcircuit} without its .ends")
    return unit


class Reader:
    """Ledare's copy of the PDK's models under `root`, which ngspice reads
    in the compatibility `behaviour`, and what a simulation that includes
    some of its files defines."""

    def __init__(self, root: Path, behaviour: str | None) -> None:
        self.root = Path(os.path.normpath(root.absolute()))
        self.behaviour = behaviour

    def loaded(self, roots: Sequence[str]) -> _Unit:
        """What a simulation that includes `roots`, in order, and what ngspice
        reads of them, defines."""
        paths = [self.root / path for path in roots]
        for path in paths:
            if not path.is_file():
                raise BinsError(
                    f"{path.relative_to(self.root).as_posix()} isn't in the copy of "
                    "the PDK's models"
                )
        try:
            cards = model_cards.read(paths, self.behaviour, kinds=_KINDS + _UNFOLLOWED)
        except model_cards.CardError as error:
            raise BinsError(str(error)) from None
        return parse(cards, self.root)


@dataclass(frozen=True)
class _Transistor:
    """The transistor that a cell holds: its model's name, in lower case,
    and its `wnflag`, as written, or None where it gives none."""

    model: str
    wnflag: str | None


def _transistor(unit: _Unit, cell: str) -> _Transistor:
    """The transistor that `cell` holds: through its subcircuit's
    instances, where `unit` defines one, or the cell itself, a model.
    Raises a BinsError where it holds none or several, or where an
    instance on the way doesn't pass on `w` and `l`."""
    name = cell.lower()
    if name not in unit.subcircuits:
        return _Transistor(name, None)
    found: list[tuple[_Instance, bool]] = []

    def walk(subcircuit: str, passes: bool, path: tuple[str, ...]) -> None:
        for instance in _one(unit.subcircuits[subcircuit], subcircuit):
            if instance.kind == "m":
                found.append((instance, passes and instance.passes))
            elif instance.name in unit.subcircuits and instance.name not in path:
                walk(instance.name, passes and instance.passes, (*path, instance.name))

    walk(name, True, (name,))
    if len(found) != 1:
        raise BinsError(
            f"{cell}'s subcircuit holds {len(found)} transistors, where Ledare "
            "holds a cell of one to its model's bins"
        )
    ((instance, passes),) = found
    if not passes:
        raise BinsError(
            f"{cell}'s subcircuit doesn't pass its w and l on to its "
            f"transistor unchanged, whose model, {instance.name}, ngspice bins "
            "by them"
        )
    return _Transistor(instance.name, instance.wnflag)


def _nm(metres: Decimal) -> Decimal:
    return metres * Decimal("1e9")


def _held(least: Decimal, most: Decimal, below: bool) -> tuple[int, int]:
    """The least and the most nanometres that ngspice takes within a bin
    from `least` to `most`, in nm: from the least up to below the most,
    `below`, or within its tolerance of either end."""
    if below:
        return (
            int(least.to_integral_value(ROUND_CEILING)),
            int(most.to_integral_value(ROUND_CEILING)) - 1,
        )
    return (
        int((least - _TOLERANCE_NM).to_integral_value(ROUND_FLOOR)) + 1,
        int((most + _TOLERANCE_NM).to_integral_value(ROUND_CEILING)) - 1,
    )


@dataclass(frozen=True)
class Behaviour:
    """How ngspice reads and bins the PDK's simulations, as its simulator's
    configuration has it: in HSPICE or Spectre compatibility (`compatible`),
    as its `spiceinit`'s `ngbehavior` sets it; the `wnflag` that its
    `spiceinit` sets, or None; and whether the netlists write each finger as
    a device."""

    compatible: bool
    wnflag: Decimal | None
    fingers_as_devices: bool

    @staticmethod
    def of(
        simulation: simulation_pb2.Simulation, cards: card_format_pb2.CardFormat
    ) -> Behaviour:
        """`simulation`'s, of the netlists that `cards`, the PDK's cards'
        facts, write, which Ledare reads as ngspice does (inpcompat.c):
        "hs" or "spe" in `ngbehavior` selects compatibility, but "ps",
        PSpice's, cancels "hs" unless "spe" cancels it. Raises a BinsError
        on PSpice compatibility, in which ngspice reads a `.lib` reference
        as an include and rewrites cards in ways that the extraction doesn't
        follow (pspice_compat)."""
        behaviour = model_cards.ngbehavior(simulation.spiceinit) or ""
        wnflag: Decimal | None = None
        for line in simulation.spiceinit:
            if found := re.match(r"\s*set\s+wnflag\s*=\s*(\S+)", line):
                wnflag = _number(found.group(1), "spiceinit: wnflag")
        hspice, pspice = "hs" in behaviour, "ps" in behaviour
        spectre = "spe" in behaviour
        if pspice and not spectre:
            raise BinsError(
                f"ngbehavior={behaviour} selects ngspice's PSpice compatibility, "
                "in which ngspice rewrites cards in ways that the extraction "
                "doesn't follow"
            )
        return Behaviour(hspice or spectre, wnflag, cards.fingers_as_devices)


def _by_finger(unit: _Unit, cell: str, transistor: _Transistor, how: Behaviour) -> None:
    """Raises a BinsError where ngspice would bin `cell`'s transistor by
    the width of all its fingers, where the check holds each finger: the
    netlist writes them as one device, and the transistor's `wnflag`, or
    else the setup's and the models' options, or else the compatibility,
    has ngspice not divide its `w` by its `nf` (`INPgetModBin`)."""
    if how.fingers_as_devices:
        return
    if transistor.wnflag is not None:
        flag = _number(transistor.wnflag.strip("'\"{} "), f"{cell}: wnflag") != 0
    else:
        flags = {*unit.wnflags, *([how.wnflag] if how.wnflag is not None else [])}
        if len(flags) > 1:
            raise BinsError(f"wnflag is set to each of {sorted(flags)}")
        flag = flags.pop() != 0 if flags else how.compatible
    if not flag:
        raise BinsError(
            f"{cell}: ngspice would bin it by the width of all its fingers "
            "(wnflag), where the check holds each finger"
        )


def bins(unit: _Unit, cell: str, how: Behaviour) -> model_bins_pb2.CellBins:
    """`cell`'s bins, of what a simulation that includes `unit` defines,
    which ngspice reads as `how` says."""
    transistor = _transistor(unit, cell)
    _by_finger(unit, cell, transistor, how)
    model = transistor.model
    found: set[tuple[int, int, int, int]] = set()
    own = cell.lower()
    for (subcircuit, name), defined in unit.models.items():
        prefix, dot, digits = name.rpartition(".")
        if not (dot and prefix == model and digits.isdigit()):
            continue
        bounds = _one(defined, name)
        if bounds is None:
            continue
        if subcircuit not in (None, own):
            raise BinsError(
                f"model {name} of {cell} is {subcircuit}'s own, a "
                "subcircuit that the cell's places, whose bins Ledare doesn't "
                "know how ngspice keeps"
            )
        below = how.compatible and subcircuit is not None
        lmin, lmax, wmin, wmax = (_nm(bound) for bound in bounds)
        widths, lengths = _held(wmin, wmax, below), _held(lmin, lmax, below)
        if widths[0] > widths[1] or lengths[0] > lengths[1]:
            raise BinsError(f"model {name} of {cell} has a bin that holds no size")
        found.add((*widths, *lengths))
    if found:
        return model_bins_pb2.CellBins(
            cell=cell,
            bins=[
                model_bins_pb2.ModelBin(
                    min_width_nm=w0, max_width_nm=w1, min_length_nm=l0, max_length_nm=l1
                )
                for w0, w1, l0, l1 in sorted(found)
            ],
        )
    if (None, model) in unit.models or (own, model) in unit.models:
        return model_bins_pb2.CellBins(cell=cell, unbinned=True)
    raise BinsError(f"{cell}: no model of the PDK's defines {model}")


def simulations(
    simulation: simulation_pb2.Simulation,
) -> list[tuple[str, list[str]]]:
    """Each simulation that `simulation` sets up, by its corner and passive
    corner, "ff/hl", with the files of the copy that it includes: the
    includes, and the files of the sections that every corner loads and of
    its MOSFET corner's and passive corner's."""

    def files(libs: Iterable[simulation_pb2.LibSection]) -> list[str]:
        return [section_files.section_file(lib.file, lib.section) for lib in libs]

    common = [*simulation.includes, *files(simulation.always)]
    found: list[tuple[str, list[str]]] = []
    for corner in simulation.corners:
        for passives in corner.passive_corners or [None]:
            name = corner.name if passives is None else f"{corner.name}/{passives.name}"
            extra = [] if passives is None else files(passives.libs)
            found.append((name, [*common, *files(corner.libs), *extra]))
    return found


def extract(
    descriptor: pdk_pb2.Pdk,
    simulation: simulation_pb2.Simulation,
    cards: card_format_pb2.CardFormat,
    models: Path,
) -> model_bins_pb2.ModelBins:
    """The bins of each MOSFET cell of `descriptor`'s device classes, in
    `models`, Ledare's copy of its models, as `simulation`, the simulator's
    configuration, loads them, in the netlists' unit and form of `cards`,
    the PDK's cards' facts (the module's docstring)."""
    how = Behaviour.of(simulation, cards)
    reader = Reader(models, model_cards.ngbehavior(simulation.spiceinit))
    cells = sorted(
        {c.nmos.cell for c in descriptor.device_classes}
        | {c.pmos.cell for c in descriptor.device_classes}
    )
    unit = Decimal(repr(cards.length_unit_m or 1.0))
    found: dict[str, tuple[str, model_bins_pb2.CellBins]] = {}
    for name, roots in simulations(simulation):
        loaded = reader.loaded(roots)
        for scale in loaded.scales or [Decimal(1)]:
            if scale != unit:
                raise BinsError(
                    f"{name}: the models scale sizes by {scale}, where the "
                    f"descriptor's unit of length is {unit} m"
                )
        for cell in cells:
            of = bins(loaded, cell, how)
            if cell in found and found[cell][1] != of:
                raise BinsError(
                    f"{cell}'s bins differ between {found[cell][0]} and {name}"
                )
            found.setdefault(cell, (name, of))
    if not found:
        raise BinsError("the descriptor sets up no simulation that loads the models")
    return model_bins_pb2.ModelBins(cells=[found[cell][1] for cell in cells])


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--descriptor", required=True)
    parser.add_argument("--simulation", required=True)
    # The PDK's cards' facts (ledare/toolbox/spice/card_format.proto), the
    # netlists' unit of length and whether fingers are written as devices.
    parser.add_argument("--spice-card-format", required=True)
    parser.add_argument("--models", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args(argv)
    descriptor = pdk_pb2.Pdk.FromString(Path(args.descriptor).read_bytes())
    simulation = simulation_pb2.Simulation.FromString(
        Path(args.simulation).read_bytes()
    )
    cards = card_format_pb2.CardFormat.FromString(
        Path(args.spice_card_format).read_bytes()
    )
    try:
        found = extract(descriptor, simulation, cards, Path(args.models))
    except BinsError as error:
        print(f"{descriptor.name}'s model bins: {error}", file=sys.stderr)
        return 1
    Path(args.output).write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
