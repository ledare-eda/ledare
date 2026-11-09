"""The bins of the models of each MOSFET cell of a PDK's descriptor, as
its simulations load them, for the device sizes' check
(ic/ledare/signoff/device_sizes/device_sizes.py): a build step, `pdk_model_bins`
(model_bins.bzl), which reads Ledare's copy of the PDK's models,
`<pdk>_models` (models.py), which the simulations include, and writes
`<pdk>_model_bins.binpb` (model_bins.proto), so that no copy of the bins
is in the repository and an edit that changes none of them reruns nothing
that reads them (decisions/pdks_and_tools.md, "A program reads the part of
a PDK's file that it needs, ...").

    model_bins --descriptor=<pdk>.binpb --models=<the copy's directory>
        --output=<pdk>_model_bins.binpb

It reads what each simulation that the descriptor sets up includes: its
`includes`, and the file of each of its `always` sections and of each
MOSFET corner's sections with each of its passive corners'
(`sections.section_file`), in which the copy has made every `.lib`
reference an `.include`, and each file that they include, relative to
the file that includes it, each card as ngspice reads it
(ic/ledare/sim/spice_cards.py), which refuses an include that isn't a card
of its own, where ngspice would include a file that it doesn't follow. Of each cell, it follows the instances of its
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
which ngspice reads a card's "$" otherwise; an include that isn't
`.include` or `.inc`, as `.inchs` and `.incpslt`, whose file ngspice
reads in a compatibility of its own, or that isn't a card of its own,
which ngspice expands where it stands before it joins continuations or
drops comments (the reader refuses both, ic/ledare/sim/spice_cards.py);
a `.lib` or `.endl` card, which the copy keeps only in a library's own
file; and a file outside the copy's root, or that isn't there. A bin's
width is a finger's: the check holds each finger to it, as ngspice bins
it where the netlist writes each finger as a device (`fingers_as_devices`)
or divides an instance's `w` by its `nf` (`wnflag`, by default in HSPICE
or Spectre compatibility, `INPgetModBin`), which the PDKs' conformance
suite simulates at the widest bin's edge
(ic/ledare/pdk/conformance_test.py).
"""

from __future__ import annotations

import argparse
import posixpath
import re
import sys
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from decimal import ROUND_CEILING, ROUND_FLOOR, Decimal, InvalidOperation
from pathlib import Path

from ic.ledare.pdk import model_bins_pb2, pdk_pb2, sections
from ic.ledare.sim import spice_cards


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
    definition with the file that it is first in. Also what it includes,
    in order, by paths relative to the copy's root, and each `scale` and
    `wnflag` option. Names are in lower case."""

    subcircuits: dict[str, dict[tuple[_Instance, ...], str]] = field(
        default_factory=dict
    )
    models: dict[tuple[str | None, str], dict[_Bounds, str]] = field(
        default_factory=dict
    )
    includes: list[str] = field(default_factory=list)
    scales: list[Decimal] = field(default_factory=list)
    wnflags: list[Decimal] = field(default_factory=list)

    def merge(self, other: _Unit) -> None:
        """Adds `other`'s definitions and options to this one's."""
        for name, defined in other.subcircuits.items():
            for value, where in defined.items():
                self.subcircuits.setdefault(name, {}).setdefault(value, where)
        for key, bounds in other.models.items():
            for value, where in bounds.items():
                self.models.setdefault(key, {}).setdefault(value, where)
        self.scales.extend(other.scales)
        self.wnflags.extend(other.wnflags)


def _one[T](defined: Mapping[T, str], name: str) -> T:
    """The definition of `name`, of `defined`, its definitions, which
    must be one."""
    if len(defined) > 1:
        places = ", ".join(sorted(set(defined.values())))
        raise BinsError(f"two definitions of {name} that differ, in {places}")
    (value,) = defined
    return value


def _beside(path: str, name: str, where: str) -> str:
    """`name`, which file `path` includes, as a path relative to the
    copy's root: relative to `path`'s directory. Raises a BinsError where
    it is outside the root."""
    joined = posixpath.normpath(posixpath.join(posixpath.dirname(path), name))
    if name.startswith(("/", "~")) or joined.startswith("../") or joined == "..":
        raise BinsError(f"{where} includes {name}, which is outside the PDK's root")
    return joined


def parse(cards: Iterable[str], path: str) -> _Unit:
    """What `cards`, of file `path` (`spice_cards.read`), define and
    include."""
    unit = _Unit()
    subcircuit: str | None = None
    instances: list[_Instance] = []
    for card in cards:
        command = card.split(None, 1)[0].lower()
        words = card.split()
        if command in (".lib", ".endl"):
            raise BinsError(
                f"{path}: a {command} card, which the copy of the models keeps "
                "only in a library's own file, which no simulation includes whole"
            )
        if command in (".include", ".inc"):
            try:
                name = sections.included(card, path)
            except sections.SectionError as error:
                raise BinsError(str(error)) from error
            unit.includes.append(_beside(path, name, path))
        elif command in (".option", ".options"):
            named = _parameters(_tokens(card)[1:])
            for option, found in (("scale", unit.scales), ("wnflag", unit.wnflags)):
                if option in named:
                    found.append(_number(named[option], f"{path}: {option}"))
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
    """Ledare's copy of the PDK's models under `root`, each file parsed
    once (`parse`), and what a simulation that includes some of them
    defines."""

    def __init__(self, root: Path) -> None:
        self.root = root
        self._units: dict[str, _Unit] = {}

    def unit(self, path: str) -> _Unit:
        """What file `path` defines and includes."""
        if path not in self._units:
            file = self.root / path
            if not file.is_file():
                raise BinsError(f"{path} isn't in the copy of the PDK's models")
            text = file.read_bytes().decode("utf-8", errors="surrogateescape")
            try:
                found = spice_cards.read(text)
            except spice_cards.CardError as error:
                raise BinsError(f"{path}: {error}") from None
            self._units[path] = parse(
                [card.text for card in found if not card.dropped], path
            )
        return self._units[path]

    def loaded(self, roots: Sequence[str]) -> _Unit:
        """What a simulation that includes `roots`, in order, and what they
        include, defines, its every file once."""
        found = _Unit()
        seen: set[str] = set()

        def visit(path: str) -> None:
            if path in seen:
                return
            seen.add(path)
            unit = self.unit(path)
            found.merge(unit)
            for included in unit.includes:
                visit(included)

        for root in roots:
            visit(root)
        return found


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
    """How ngspice reads and bins the descriptor's simulations: in HSPICE or
    Spectre compatibility (`compatible`), as its `spiceinit`'s
    `ngbehavior` sets it; the `wnflag` that its `spiceinit` sets, or None;
    and whether the netlists write each finger as a device."""

    compatible: bool
    wnflag: Decimal | None
    fingers_as_devices: bool

    @staticmethod
    def of(simulation: pdk_pb2.Simulation) -> Behaviour:
        """`simulation`'s, which Ledare reads as ngspice does (inpcompat.c):
        "hs" or "spe" in `ngbehavior` selects compatibility, but "ps",
        PSpice's, cancels "hs" unless "spe" cancels it. Raises a BinsError
        on PSpice compatibility, in which a card's "$" is no comment, which
        `spice_cards.read` reads as one."""
        behaviour = ""
        wnflag: Decimal | None = None
        for line in simulation.spiceinit:
            if found := re.match(r"\s*set\s+ngbehavior\s*=\s*(\S+)", line):
                behaviour = found.group(1)
            if found := re.match(r"\s*set\s+wnflag\s*=\s*(\S+)", line):
                wnflag = _number(found.group(1), "spiceinit: wnflag")
        hspice, pspice = "hs" in behaviour, "ps" in behaviour
        spectre = "spe" in behaviour
        if pspice and not spectre:
            raise BinsError(
                f"ngbehavior={behaviour} selects ngspice's PSpice compatibility, "
                "in which a card's $ is no comment, which Ledare reads as one"
            )
        return Behaviour(hspice or spectre, wnflag, simulation.fingers_as_devices)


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


def simulations(simulation: pdk_pb2.Simulation) -> list[tuple[str, list[str]]]:
    """Each simulation that `simulation` sets up, by its corner and passive
    corner, "ff/hl", with the files of the copy that it includes: the
    includes, and the files of the sections that every corner loads and of
    its MOSFET corner's and passive corner's."""

    def files(libs: Iterable[pdk_pb2.LibSection]) -> list[str]:
        return [sections.section_file(lib.file, lib.section) for lib in libs]

    common = [*simulation.includes, *files(simulation.always)]
    found: list[tuple[str, list[str]]] = []
    for corner in simulation.corners:
        for passives in corner.passive_corners or [None]:
            name = corner.name if passives is None else f"{corner.name}/{passives.name}"
            extra = [] if passives is None else files(passives.libs)
            found.append((name, [*common, *files(corner.libs), *extra]))
    return found


def extract(descriptor: pdk_pb2.Pdk, models: Path) -> model_bins_pb2.ModelBins:
    """The bins of each MOSFET cell of `descriptor`'s device classes, in
    `models`, Ledare's copy of its models (the module's docstring)."""
    reader = Reader(models)
    simulation = descriptor.simulation
    how = Behaviour.of(simulation)
    cells = sorted(
        {c.nmos.cell for c in descriptor.device_classes}
        | {c.pmos.cell for c in descriptor.device_classes}
    )
    unit = Decimal(repr(simulation.length_unit_m or 1.0))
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
    parser.add_argument("--models", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args(argv)
    descriptor = pdk_pb2.Pdk.FromString(Path(args.descriptor).read_bytes())
    try:
        found = extract(descriptor, Path(args.models))
    except BinsError as error:
        print(f"{descriptor.name}'s model bins: {error}", file=sys.stderr)
        return 1
    Path(args.output).write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
